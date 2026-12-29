<!-- help-ids: operandi.item.exportSelected ; template: concept ; since: 0.1.0 -->
# Export selected layers

**Export Selected Layers** writes only the items you picked to a file, in
any format under **File > Export**, or gives every layer a file of its
own. Your scene, its name and its selection stay as they are.

1. Select the items in the [Items list](../panels/items-list.md).
2. Right-click one of them and choose **Export Selected Layers…**.
3. Set the options and click **OK**.
4. Pick a file, or a folder for separate files.

The item selection decides, in every selection mode. Selected vertices or
polygons play no part. Hidden layers are written too; formats that can't
mark a layer hidden write it visible, and the status line says so.

## Options

| Option | What it does | Default |
|---|---|---|
| **Format** | The file type. | Wavefront OBJ |
| **Export All Layers** | Writes every mesh layer, whatever is selected. Instances, locators and groups are left out. | Off |
| **Individual/Separate Files** | Writes one file per layer, named after it, into the folder you pick. Layers with the same name are numbered. | Off |
| **Just Layers (No Children or Materials)** | Leaves out children, material settings, and the default camera and light. | Off |

The dialog remembers what you chose last time.

## What comes along

- **One item selected**: its children come too, at every depth. OBJ files
  never bring children, and **Just Layers** leaves them out.
- **Several items selected**: only those items. Select the children too if
  you want them.
- **Separate files**: each layer counts as selected on its own.
- **Parents** you didn't select are not written. The item goes to the top
  level of the file and stays where it is in your scene.
- **Instances** of a mesh you didn't select are written as ordinary meshes.
- **Materials**: only the ones the exported polygons use. With **Just
  Layers**, polygons keep their material names but the colors and other
  settings are left out.
- **Default camera and light**: USD files also get a new default camera and
  light, and glTF files a new default camera. Turn on **Just Layers** to
  leave them out.
- **Instancers** bring their copies. **Export All Layers** leaves the copies
  out, as it does all instances.

## Separate files

If files with those names are already in the folder, you're asked before
they're replaced. A layer whose name contains a slash can't be a file name:
the export stops there and tells you which layer to rename. Selected items
that the format has nothing to write for, such as a camera in an OBJ
export, are skipped and listed in the status line.

## From a script

`operandi.item.exportSelected filename:"/path/part.fbx"` exports the
selection without asking. Add `allLayers:true`, `justLayers:true`, or
`separate:true` with a `format:` and a folder as the filename. Scripts
replace existing files without a question.
