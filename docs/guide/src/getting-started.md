<!-- help-ids: scene.new, scene.open, scene.importReference, scene.save, scene.saveAs, scene.close, app.undo, app.redo, Frame All, Frame Selection, operandi.help.navigation ; template: tutorial ; since: 0.1.0 -->
# Getting started

Operandi is a free, open-source polygon modeler. You build 3D models from
points, edges and polygons, shape them with modeling tools, give them
materials and lights, and render pictures of them. Operandi is licensed
under the GPL v3.

This page gets you from download to a saved scene you can turn around in.

> **Cmd, Ctrl or Control?** This guide writes keyboard shortcuts with
> **Ctrl**, such as **Ctrl+S**: on a Mac, press **Cmd** wherever a shortcut
> says **Ctrl**. In clicks and drags the guide writes **Control**, such as
> **Control**-click: that is the real Control key on every system, a Mac's
> too. **Alt** is the **Option** key on a Mac keyboard.

## Install Operandi

Operandi's builds are on the project's
[releases page](https://github.com/operandi3d/operandi/releases). Each
release has one file per system.

### macOS

The Mac build is for Apple silicon Macs. It is signed and notarized, so
macOS opens it without extra warnings.

1. Download `Operandi-<version>-macOS.dmg`.
2. Open the disk image.
3. Drag **Operandi** to **Applications**.
4. Open Operandi from your Applications folder.

### Windows

The Windows build is for 64-bit Windows. It isn't signed, so Windows
SmartScreen warns you the first time you run it.

1. Download `Operandi-<version>-Windows-x64.zip`.
2. Unzip it to any folder.
3. Run `Operandi.exe`.
4. If Windows says it protected your PC, click **More info**, then
   **Run anyway**.

### Linux

The Linux build is an AppImage for x86_64.

1. Download `Operandi-<version>-Linux-x86_64.AppImage`.
2. Make it runnable: `chmod +x Operandi-<version>-Linux-x86_64.AppImage`.
3. Open it.

Each release also lists a `SHA256SUMS.txt` file, so you can check that a
download arrived intact.

### Rendering on the graphics card

Renders use your graphics card when Operandi supports it, and your
computer's processor otherwise. Nothing needs switching on.

- **macOS:** the Mac's built-in graphics.
- **Windows:** NVIDIA and AMD cards, with their normal drivers.
- **Linux:** NVIDIA cards with NVIDIA's own driver. AMD cards also need
  AMD's HIP runtime (part of ROCm, often packaged as `libamdhip64` or
  `rocm-hip-runtime`).

If the card can't render a picture (an old driver, or a scene too big
for its memory), Operandi finishes it on the processor and keeps using
the processor until you restart.

## First launch

Operandi opens with a new, empty scene and the **Model** tool set. The big
area in the middle is the **3D view**, where you see and shape your model.
[Interface](interface/window.md) names every part of the window.

## Create, open and save a scene

A scene holds everything you make: meshes, materials, lights and cameras.
Operandi saves scenes as `.opscene` files.

### Start a new scene

1. Choose **File > New**.

The new scene opens in its own tab, so the scene you were working on stays
open.

### Open a scene

1. Choose **File > Open…**.
2. Pick an `.opscene` file and click **Open**.

Choose **File > Import…** to add a model to the current scene. Supported
formats include OBJ, STL, glTF, FBX, USD and [Alembic](reference/abc-files.md).

If Operandi says a file is **probably damaged**, nothing was imported and
your scene is as it was. Export or download the file again.

A scene saved by a newer Operandi than the one you are running may not
open: Operandi then says the scene was saved by a newer version. Update
Operandi to open it. Scenes from older versions always open.

> **Tip:** A file that Dropbox or iCloud Drive keeps online-only can't be
> opened until it's on your Mac. Operandi says so instead of opening it. In
> Finder, right-click the file, choose **Make Available Offline**, and open
> it again.

### Save a scene

1. Choose **File > Save**, or press **Ctrl+S**.
2. The first time, pick a folder and a file name, then click **Save**.

To save a copy under a new name, choose **File > Save As…**. To close the
scene, choose **File > Close Scene** (**Ctrl+W**). If the scene has unsaved
changes, Operandi asks before closing it.

### Go back to the saved scene

Choose **File > Revert** to put the scene back to its last saved version. If
that would lose changes or undo steps, Operandi asks first: **OK** goes back,
**Cancel** keeps everything as it is. You can't undo it.

Only the scene you're working on goes back, and your views stay where they
are. **Revert** is grey until the scene has been saved once. If the file is
missing or can't be read, Operandi says so and your scene stays as it was.

### Rename a scene

To rename the scene, double-click its name at the top of the **Items**
list, or right-click it and choose **Rename…**. A scene's name is its file
name, so a saved scene's file is renamed in its folder. A scene that was
never saved opens **Save As** with the new name filled in.

### After a crash or a forced quit

While a scene has unsaved changes, Operandi keeps a recovery copy of it
beside your settings. It writes the copy in the background, 15 seconds
after a change at the soonest; a very large scene takes a while to write,
so its copy is written less often (about a tenth of the time goes to
writing, at most).

If Operandi didn't close properly, the next launch asks **Recover Scene**:

- **OK** opens the unsaved scene. Use **File > Save As…** to keep it.
- **Discard** deletes the recovery copy.
- **Cancel** leaves the copy alone and asks again at the next launch.

The copy of a very large scene shows its size in the question and is only
read once you choose **OK**; a window says so while it reads.

If your graphics card's driver stops and restarts while Operandi is open
(on Windows the screen may flash black for a moment), Operandi can't draw
its window any more. It writes the recovery copy at once, says so in a
message, and starts again; the new window asks **Recover Scene** as above.
Saved scenes with no unsaved changes open again by themselves.

After a crash, the next launch also asks **Report Crash**. **OK** opens
a crash report on GitHub in your browser with the details already filled
in, so all you need to do is press **Submit new issue**. Nothing is sent
until you do. **Cancel** asks again next time; **Don't Ask** forgets this
crash.

If Operandi stopped because the computer ran out of memory, the next
launch says so: **Report Crash** reads "Operandi crashed last time:
Operandi ran out of memory". **OK** opens a crash report in your
browser with the details already filled in: press **Submit new issue**
and you're done (saying what you were doing helps, but it's optional).
Closing other programs, or opening
a smaller scene, may help; on Windows a bigger page file lets the
computer lend Operandi more.

On Windows, a crash inside a graphics driver or the renderer is caught
the same way: the next launch says "Operandi stopped unexpectedly", with
which program file it happened in. **OK** sends you to the same
filled-in crash report; updating the graphics driver often helps.

## Move around the 3D view

You move around with the **Alt** key held down and a mouse drag in the
**3D view**. These are the standard navigation keys:

| To | Do this |
|---|---|
| Orbit (turn around the model) | **Alt** + left drag |
| Orbit and let the view spin on (Mac) | **Option+Command** + left drag, let go while moving |
| Pan (slide the view) | **Alt+Shift** + left drag |
| Zoom | **Alt+Control** + left drag, or turn the scroll wheel |
| Roll (tilt the view) | **Alt** + middle drag |
| Look around (turn the view on the spot) | **Alt** + right drag |
| Pan up and down only | **Alt+Shift** + right drag |
| Zoom to a box | **Alt+Control** + right drag a rectangle |

**Top**, **Bottom**, **Front**, **Back**, **Left** and **Right** views
always face the same way: there the orbit drag slides the view instead,
and the look around drag does nothing. To turn, switch the view to
**Perspective** or **Orthographic** in its view menu. **Bottom** is
**Top** seen from below: X points left and Z points down.

Zooming in heads for the surface under the pointer. With nothing there,
it closes in on the middle of the view, down to a hundredth of a
millimetre, and the grid gets finer as you go.

As soon as you hold the keys over a view, and while you drag, the
pointer shows what the drag does: a circular arrow to orbit (also for
roll and look around), four arrowheads to pan, a magnifying glass to
zoom (also for zoom to a box). The shape is set when you press the
button and holds until you let go, even if you change keys or the
pointer leaves the view.

You can also drag the **Navigation buttons** at the right of the
**View header** to pan, orbit and zoom without a key held. Hovering
one shows its pointer.
Looking through a camera, **A** and **Shift+A** move the camera itself
(without turning it) and focus it on what they fit.

These keys help you find your model again:

| To | Press |
|---|---|
| Fit the whole scene in the view | **A** (**View > Frame All**) |
| Fit the selection in the view | **Shift+A** (**View > Frame Selection**) |
| Zoom in or out twice as far | **Shift+.** or **Shift+,** in **Vertices**, **Edges** or **Polygons** mode |
| Zoom in or out a step | **.** (period) or **,** (comma), except in **Items** mode, where they step through time |
| Top, Front or Right view | **Numpad 1**, **Numpad 2** or **Numpad 3** |
| Bottom, Back or Left view | **Shift+Numpad 1**, **Shift+Numpad 2** or **Shift+Numpad 3** |
| Back to the perspective view; again to look through the scene's camera, and again to come back to where you were | **Numpad .** |
| Draw the active meshes shaded, textured, with a matcap, as wireframe, solid or by vertex map | **Numpad 4**, **5**, **6**, **7**, **8** or **9** |
| Show or hide the work plane in this view | **Numpad \*** |
| Show the active meshes' wireframe: none, light or dark | **Numpad /**, **Shift+Numpad /** or **Ctrl+Numpad /** |
| Fill the window with this view, and back | **Numpad 0** or **Alt+0** |

With nothing to fit (an empty scene, or every mesh hidden), **A** frames
a 2 m box at the middle of the world, so you're back at a normal view
without losing your viewing angle. **Shift+A** with nothing selected fits
the whole scene, like **A**.

Operandi always opens, and every new scene starts, at the normal perspective
angle, however you left the view last time.

**View > Navigation Help** shows these gestures in the message line at the
bottom of the window.

> **Tip:** If your hand already knows another set of navigation gestures,
> **System > Preferences…** (**Ctrl+,**; on a Mac, **Operandi >
> Preferences…**) has other presets under **Input**,
> such as middle-button navigation without **Alt**.

## Undo and redo

Operandi keeps a history of your changes, so you can step back and forward
through them.

- **Undo**: press **Ctrl+Z** or choose **Edit > Undo**.
- **Redo**: press **Ctrl+Shift+Z** or choose **Edit > Redo**.

On Windows and Linux, the **Undo** and **Redo** buttons at the top of the
window do the same.

The **Edit** menu names the change that **Undo** will take back, so you
know what you are undoing before you do it. While a tool is active, each
drag is its own undo step.

## What you learned

- Where to download Operandi and how to install it.
- How to start, open, save and close a scene.
- How to orbit, pan and zoom the [3D view](interface/window.md), and how to
  frame your model.
- How to undo and redo.

Next, meet the rest of the window in [Interface](interface/window.md), or make
something move, bend or shine: [Animation basics](animation/basics.md),
[Rigging basics](rigging/basics.md), [Rendering basics](rendering/basics.md).
