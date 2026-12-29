<!-- help-ids: scene.importReference format:gltf ; template: concept ; since: 0.1.0 -->
# glTF files

**File > Import…** and **File > Open…** read glTF files (`.gltf` and `.glb`) as a whole scene: the items with their places and parents, their materials with pictures, cameras and lights. **File > Export ▸ glTF** and **glTF Binary** write them the same way.

## What comes in

- **Items and parents.** Every node of the file becomes an item under its parent, with its own position, rotation and scale. A node with a mesh becomes a mesh item, a camera node a camera, a light node a light, and any other node a **Group Locator**. A mesh's points stay in the mesh's own space, so moving the parent moves everything under it.
- **Instances.** When several nodes show the same mesh, the mesh comes in once and the other items are **Mesh Instances** of it. Copies a file asks to draw many times (GPU instancing) come in as Mesh Instances under their node.
- **Materials.** Each material becomes a material group in the **Shader Tree**, named after the material, with a **Material** and an **Image Map** layer per picture: base colour, metallic, roughness, normal, occlusion, emissive, alpha and the rest the file uses. The Material gets the file's factors, including clearcoat, sheen, transmission, specular, IOR and emission strength.
- **Pictures.** Pictures stored inside the file are unpacked into a folder named `<file name>_textures` next to the file, so the scene can find them. Pictures next to the file are used where they are.
- **Texture coordinates and colours.** Every UV set comes in: the first as **Texture**, the next as **Texture 2** and so on. Vertex colours come in as a colour map named **Color**.
- **Morph targets** come in as relative morph maps, in the file's order, named as the file names them (otherwise **Morph 1**, **Morph 2** and so on). When the file gives the morph targets weights, each one gets a **Morph Influence** in the mesh's **Mesh Stack** at that strength, and a weights animation comes in as keys on those strengths.
- **Cameras** keep their field of view and clipping. **Lights** (directional, point and spot) keep their colour, cone and brightness.

A glTF file is in metres with Y up, so nothing is rescaled.

## What is left out

The import report lists what didn't come in. The common ones:

- Skins, material variants, and any animation other than morph target weights. When a file has several animations that move the same weights, only the first comes in.
- The normal and tangent changes a morph target carries (Operandi works out normals itself).
- Compressed files (Draco or meshopt) are refused with the name of what they need. WebP and KTX2 pictures are left out.
- A few material pictures: clearcoat normal and roughness, sheen and thickness. Their factors still come in.
- Vertex colours don't tint the material yet; they're kept as the **Color** map.

## What goes out

- **Items and parents.** Every visible mesh item, **Group Locator**, camera and light becomes a node under its parent, with its own position, rotation and scale. An item that glTF has no node for (a backdrop, say) is left out, and the items under it move up to the next item above, keeping their places.
- **Instances.** A **Mesh Instance** shares its mesh with the original, so the file holds the mesh once.
- **Materials** are what the renderer shades with: base colour, alpha, metallic, roughness, normal map, occlusion, emission, clearcoat, sheen, transmission, specular and IOR. Pictures go inside the file. When a picture's channels don't match what glTF expects (roughness in the red channel, for example), Operandi writes a new picture that does.
- **UV maps and colours.** Every UV map goes out, **Texture** first, and the **Color** map as the vertex colours.
- **Morph maps** go out as morph targets in the list's order, with their names. An absolute morph goes out as the distance each point moves. Each morph target's weight is its **Morph Influence** strength at the current frame (0 when the map has none). With several Morph Influences on one map, the last one in the **Mesh Stack** gives the weight, and one that's turned off gives 0. Keys on a strength aren't written; the export report names those meshes.
- **Lights.** Directional, point and spot lights go out; other kinds are left out and the export report says so.

The **File I/O** preferences choose what goes out: all items, the selection, or the selection with everything under it, and whether materials, geometry and tangents are written.

## Tips

- A file Operandi exported comes back with its materials exactly as they were saved.
- Turn on **Save Tangent Basis** in the File I/O preferences when a material uses a normal map, so other programs shade it the same way.
- Keep the `_textures` folder next to the scene you save, or the pictures show as missing.

## Related

- [File menu](../menus/file.md)
