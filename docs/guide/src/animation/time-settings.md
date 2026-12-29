<!-- help-ids: operandi.time.settings ; template: panel ; since: 0.1.0 -->
# Time settings

The gear at the right end of the timeline opens **Time Settings**: the scene's frame rate, how times are shown, its frame ranges and how playback and keying behave. Every change applies as you make it. There is no OK button, and closing the popover keeps what you changed.

## Open and close it

1. Open the timeline with the clock button.
2. Click the gear (**⚙**) at the timeline's right end.

Click the gear again, click anywhere outside the popover or press Esc to close it. A dropdown inside it opens over it, and picking from that dropdown leaves the popover open.

## Its rows

| Row | What it does |
|---|---|
| **Frame Rate** | Picks a standard rate: **Film 24**, **PAL 25**, **NTSC 29.97**, 30, 48, 50 or 60 frames a second. |
| **Rate** | Any other frame rate. |
| **Time Display** | How times are written: **Frames**, **Seconds**, **SMPTE** or **Film Code**. |
| **Scene Start**, **Scene End** | The first and last frame of the whole scene. |
| **Current Start**, **Current End** | The part of the scene the timeline shows and plays. |
| **Auto Key** | Whether changing a value sets a key: **Off**, **Animated** (only channels that already have keys) or **All**. |
| **End Behavior** | What playback does at the end of the range: **Hold**, **Repeat** or **Wrap**. |
| **Time Snap** | Keeps the current time, and keys you drag, on whole frames. |
| **Play Real Time** | Plays at the scene's frame rate, skipping frames if needed. Off, playback shows every frame, however long each one takes. |
| **Auto Update Existing Keys** | A change made exactly on a key updates that key. Only available while **Auto Key** is **Off**. |
| **Sound** and the rows below it | The timeline's sound: see [Sound on the timeline](timeline-audio.md). |

## Working while it plays

On a scene that takes a while to show each frame (rigs, physics, many moving items), playback doesn't hold up the rest of Operandi. Between two frames of the scene, the viewport and panels keep drawing, so you can orbit, pan, hover and click the timeline buttons while it plays. While you work (move the pointer, press keys or navigate), playback leaves more time to you. With **Play Real Time** on, it then skips frames to keep the scene's rate; with it off, it shows every frame and plays slower until you stop working.

## Play and step from the keyboard

In **Items** mode, with the pointer over a 3D view:

| To | Press |
|---|---|
| Play or stop | **/** |
| Step one frame back or forward | **,** or **.** |
| Key the selected items' position, rotation or scale | **Shift+W**, **Shift+E** or **Shift+R** |
| Key all three at once | **Shift+Y** |

In the other selection modes these keys do other jobs: **,** and **.** zoom, for example.

## Change a frame number

- **Type** a number in the box and press Enter or Tab.
- **Drag the small arrows** at the right of the box: right raises it, left lowers it. The scene follows as you drag, and the whole drag is one undo step.
- **Click the arrows**: the right half adds one frame, the left half takes one away. Hold Shift to step by ten.

## Related

- [Animate menu](../menus/animate.md): **Settings…** opens the same settings in a window.
- [Playblast](playblast.md)
