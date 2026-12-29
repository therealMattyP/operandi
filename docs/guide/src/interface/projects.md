<!-- help-ids: operandi.project.new, operandi.project.set ; template: concept ; since: 0.1.2 -->
# Projects

A project is a folder that keeps everything for one job together: scenes,
pictures, renders, caches and exports. Make one with **File > New
Project…**, or pick an existing one with **File > Set Project…**. The
active project's name shows in the window title, and Operandi opens it
again next time. You don't need a project: a scene on its own works the
same as always.

## The folders

A new project gets these folders (the project file
`operandi.project.toml` can rename or move any of them):

| Folder | What goes there |
|---|---|
| `scenes` | your `.opscene` files; Open and Save start here |
| `sourceimages` | textures, HDRIs, IES files, baked and painted maps |
| `references` | backdrop and camera background pictures, and the timeline's sound |
| `renders` | saved renders, passes, frame ranges and playblasts |
| `cache` | MDD caches, VDB sequences and baked splat files |
| `exports` | everything from **File > Export** |
| `materials` | MaterialX files and material presets |
| `scripts` | Python scripts; **Run Script…** starts here |
| `assets`, `workspaces` | reusable parts, and layouts shared with **File > Project Presets** |

## Files land in the right place

While a project is set:

- File panels start in the matching folder. A panel for a picture starts
  in `sourceimages` (or `references` for backdrops and camera
  backgrounds), unless the last picture you used is already in the
  project, in which case it starts there.
- A picture, HDRI or IES file you pick or drop from outside the project
  is copied into it first (Preferences > File I/O > **Copy Added Files
  into the Project**, on by default). The original is never moved.
- Importing or opening a model file (OBJ, LXO, glTF, FBX and the rest)
  copies the textures it uses into `sourceimages` the same way. Pictures
  inside a `.usdz` file are unpacked there. Big caches (VDB, splats, MDD)
  and linked scene files are left where they are.
- With **Also Save Every Render to Pictures** on (Preferences >
  Rendering), each render is saved to `renders` instead of Pictures.

## Moving a project

When you save a scene inside a project, the files it uses from inside the
project (pictures, IES files, VDB and splat files, MDD caches, Reference
items) are stored relative to the project. Copy or move the whole project
folder, to another drive or another computer, and the scene still finds
them. Files from outside the project keep their full path.
