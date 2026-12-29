<!-- help-ids: operandi.view.playblast, operandi.render.cancelRange ; template: tool ; since: 0.1.0 -->
# Playblast

A playblast records the 3D view over a frame range as a movie, so you can check timing and motion long before a full render. The overlays (the view's buttons, labels and axis widget, handles, selection, and the wireframe over a shaded style) are left out. To record wires, set the view's style to **Wireframe** or **Hidden Line** first. Every mesh records in the look of the selected ones, even where the view draws unselected meshes in **Wireframe**. To record unselected meshes in a look of their own, change their **Shading Style** in **Viewport Properties** first. To record them in **Wireframe** beside shaded ones, save the view as a preset of your own and use that.

## Record a playblast

1. Choose **Animate > Playblast…**.
2. Check **First Frame** and **Last Frame**. They start as the current range; a range that begins below 0 is fine.
3. Pick a **Camera** from the list: **Active View** records the 3D view as it is, **Render Camera** looks through the scene's render camera, and below them every camera in the scene is listed by name.
4. Pick a **Size**, for example **50 %** for a quick check, and a **Format**. With **MOV Movie (ProRes)** or **PNG Image Sequence** you can turn on **Transparent Background**.
5. For a long shot, set **Frame Step** to record only every second or third frame, and turn on **Frame Numbers** to print each frame's number in the movie's lower left corner.
6. Change **Folder** if you like, typed or picked with **Browse…** under it.
7. Click **OK**. The timeline shows the progress; **Stop the frame render or playblast** on the timeline stops it.

When it is done the movie opens in your system's player.

## Which view is recorded

A playblast records the active view when that is a 3D view. If another kind of panel is active, such as a UV view or a kit's view, it records another 3D view on screen in the main window. With no 3D view there, nothing is recorded and the status line says a 3D view is needed.

It keeps to that view until it ends, even if you click in another one. Keep the view on screen: closing it or hiding it behind another panel stops the playblast.

## What you get

- **Through a camera** the movie is exactly the camera's render size (its Resolution Override, else the scene's Frame Width and Height) times the size multiplier. The dimmed band around the camera's frame is not in the movie. A movie larger than the 3D view on screen is scaled up from it, so for sharp results make the view large or pick a Size below 100 %.
- **In Camera view with Camera set to Active View**, the movie is the camera's frame at the size it has on screen.
- **Otherwise** it is the whole view at its size on screen, times the multiplier.

## Formats

| Format | What it writes |
|---|---|
| MP4 Movie (default) | H.264 in an .mp4 that plays in browsers, chat apps, QuickTime and on phones. |
| MOV Movie | ProRes in a .mov, for editing. |
| PNG Image Sequence | PNG frames only, in a `<name>_frames` folder. |

A movie needs ffmpeg installed (for example through Homebrew). To use a particular ffmpeg, set the environment variable `OPERANDI_FFMPEG` to its full path before starting Operandi. Operandi asks ffmpeg which encoders it has and uses the best one: libx264, else the system's own H.264 encoder. Without ffmpeg you get the PNG frames instead, and the status line says so. ffmpeg's report is written next to the movie as `<name>.ffmpeg.log`.

With a **Frame Step** above 1 the movie plays at the scene's frame rate divided by the step, so the motion keeps its real speed. Frame numbers are drawn by ffmpeg; if your ffmpeg can't draw text, the movie is written without them and the status line says so. PNG frames never carry numbers.

## Transparent background

**Transparent Background** leaves out the background and grid so you can place your playblast over other footage in an editor or compositor.

- **PNG Image Sequence** writes PNG frames with an alpha channel.
- **MOV Movie (ProRes)** writes ProRes 4444 with alpha. If your ffmpeg lacks that encoder, the app uses QuickTime Animation or PNG inside the MOV file.
- **MP4 Movie (H.264)** greys out **Transparent Background**.

Use a GPU-backed 3D view with a built-in shading style. The grid and environment picture disappear from the recorded view while it runs. Environment lighting and reference images (Backdrop items) still contribute to the picture. Soft edges keep their partial transparency.

## Names and versions

Playblasts go to the project's `renders` folder unless you give a **Folder**. **File Name** is a template; the default `<scene>_<camera>_v<v>` gives names like `shot010_Camera_v003.mp4`.

| Token | Becomes |
|---|---|
| `<scene>` | The scene's file name (`untitled` before it's saved) |
| `<camera>` | The camera's name, or the view's (`perspective`, `top`…) |
| `<date>`, `<time>` | Today's date and the time, as `20261128` and `141500` (UTC) |
| `<v>` | The next free version number, as `001` |

An existing movie is never overwritten: a name that is taken gets the next `_v###`.

## Properties

The dialog offers the sizes 25 %, 50 %, 100 %, 150 % and 200 %; a typed command takes any multiplier from 0.05 to 4, and an exact `width` and `height`.

| Name | What it does | Default |
|---|---|---|
| `start`, `end` | Frames to record | Current range |
| `camera` | `view`, `render` or a camera's id | `view` |
| `width`, `height` | An exact picture size before the multiplier | Camera's render size, or the view's |
| `scale` | Size multiplier, 0.05 to 4 | 1 |
| `format` | `mp4`, `mov` or `images` | `mp4` |
| `name` | Name template | `<scene>_<camera>_v<v>` |
| `step` | Record every n-th frame, 1 to 100 | 1 |
| `burnIn` | Print the frame number into the movie | Off |
| `alpha` | Transparent background (`mov` or `images` only) | Off |
| `keep` | Keep the PNG frames next to the movie | Off |
| `open` | Open the result when done | On |

## Related

- [Animate menu](../menus/animate.md)
