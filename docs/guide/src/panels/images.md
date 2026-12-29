<!-- help-ids: Images, operandi.clip.rename, operandi.clip.delete, operandi.clip.replace, operandi.clip.addSequence, operandi.clip.sequence ; template: panel ; since: 0.1.2 -->
# Images

The **Images** list shows every picture the scene uses: the images behind
Image Map layers, Backdrops and camera backgrounds. Open it from the small
content icons at the top of the right side panel (**Cmd+Numpad 6** opens
that panel), or add it to a panel group with **+** > **Data Lists** >
**Images**.

## Parts

| Part | What it does |
|---|---|
| **Load Image…** | Adds a picture file to the scene's images without putting it on a layer. **Cmd+I** does the same from anywhere. |
| **Load Sequence…** | Adds numbered picture files as one moving image. See [Image sequences](#image-sequences). |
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

## Image sequences

An image sequence is a folder of numbered pictures, such as
`fire.0001.png`, `fire.0002.png` and so on, shown one after another as the
timeline moves. Use one wherever you use an image: on an Image Map layer, a
Backdrop or a camera background. The 3D view and renders show the picture
for the current frame.

1. Click **Load Sequence…** and pick any one of the files. Operandi finds
   the rest by their names.
2. Pick the new image, for example `fire.[####]`, in an Image Map layer's
   **Image** list, or in a Backdrop's or camera's image field.
3. Move the timeline to play it.

The number is the last one in the name, before the extension. Everything
else in the name has to match.

Click a sequence in this list, or select an Image Map layer that shows it,
to change its settings. They apply everywhere the sequence is used.

| Setting | What it does |
|---|---|
| **First Frame**, **Last Frame** | The numbers of the first and last file to show. They start at the lowest and highest number found. |
| **FPS Multiplier** | How many files pass per frame of the timeline. `0.5` shows each file for two frames; `2` shows every second file. |
| **Start Frame** | How many frames later the sequence starts, counted after **FPS Multiplier**. Until then the first file shows. |
| **End Behavior** | What happens after the last file. **Hold** keeps it, **Repeat** starts over, **Mirror** plays backwards and then forwards again. |
| **Frame Hold Type** | What a missing number shows. **On** keeps the file before it; **Off** shows nothing, so what is underneath shows. |

The line under the settings names the file that shows now.

- **Rendered more frames?** Right-click the sequence and choose **Reload**
  to find them, then raise **Last Frame**.
- A sequence's files stay where they are: they aren't copied into your
  project folder. Keep them inside it if you want to move them together.
- You can't paint on a sequence, and its settings can't be animated yet.

## Save a painted image

While a paint tool is on, the UV view shows the image you are painting
behind the UVs.

1. Open the **File** menu. **Save Image** has the image's name after it.
2. If that is the image you want, click it. **Save Image As…** asks for a
   new file.
3. If not, open **Texture > Images** and click the right image, then save.

**Save Image** follows the layer you paint until you click an image in
**Texture > Images**. It then stays with that image, also with the window
closed, until you click another or add a new texture. Painting always goes
into the layer you picked, whichever image is clicked there.

**Save All Images** saves every changed image.

The Preview, the Cycles and Storm views, bakes and final renders show an
image as it is painted now, even before you save it. While a brush stroke
goes on they wait for its end.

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
- `operandi.clip.addSequence filename:<path of any one file>`
- `operandi.clip.sequence image:<name> first:<n> last:<n> speed:<n> start:<n>
  end:hold|repeat|mirror hold:on|off` (leave out what stays the same)
- `clip.addStill filename:<path>` (Load Image…) and `clip.reload <name>`
  (Reload)
