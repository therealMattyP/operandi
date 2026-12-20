<!-- help-ids: Images, operandi.clip.rename, operandi.clip.delete, operandi.clip.replace ; template: panel ; since: 0.1.2 -->
# Images

The **Images** list shows every picture the scene uses: the images behind
Image Map layers, Backdrops and camera backgrounds. Open it from the small
content icons at the top of the right side panel (**Cmd+Numpad 6** opens
that panel), or add it to a panel group with **+** > **Data Lists** >
**Images**.

## Parts

| Part | What it does |
|---|---|
| **Load Image…** | Adds a picture file to the scene's images without putting it on a layer. |
| **Name** | The image's name. A new image is named after its file, without the extension. Double-click the name, or choose **Rename…**, to change it. |
| **Size** | The picture's width and height in pixels. |
| **Format** | The file's type, from its extension (PNG, JPG, EXR…). |

Hold the pointer over a row to see the file's full path. Double-click a
row to show the picture in the **Image Preview** window.

## Image Preview

The **Image Preview** is a window of its own for looking at a texture up
close. It is separate from the Render window: it never adds an entry to the
render history.

- **Open it:** double-click an image in this list, an image layer in the
  **Shader Tree**, or the **Image** field or its preview in **Properties**.
- **Close it:** double-click the same image again, or use the window's
  close button. Double-clicking a different image shows that one in the
  same window.
- **Look around:** scroll to zoom at the pointer. Middle-drag or
  **Alt**-drag to pan, **Shift+Alt**-drag to zoom. The **Pan** and **Zoom**
  buttons in the top-right corner do the same when dragged, and **Fit**
  fits the whole picture in the window again.

The picture shows as stored in its file, fitted to the window, with its
name in the title bar. After **Reload** or **Replace…**, the preview shows
the new picture. If the file can't be read, the window says why. The
window keeps its size and place until you quit.

## The row menu

Right-click an image:

| Item | What it does |
|---|---|
| **Rename…** | Renames the image. Layers still named after the image follow the new name; layers you renamed keep their names. Two images can't share a name. |
| **Delete** | Removes the image from the scene. If a layer, Backdrop or camera background shows it, you are asked first. Those keep their settings and show no image. |
| **Reload** | Reads the file from disk again, after you changed it in a paint program. |
| **Replace…** | Picks another file for the image. Every layer, Backdrop and camera background that showed the old picture shows the new one, with its settings kept. |
| **Open Image Folder** | Shows the file in Finder (Explorer on Windows). |

Each change is one undo step.

## Command lines

- `operandi.clip.rename image:<name> name:<new name>`
- `operandi.clip.delete image:<name>`
- `operandi.clip.replace image:<name> filename:<path>`
- `clip.addStill filename:<path>` (Load Image…) and `clip.reload <name>`
  (Reload)
