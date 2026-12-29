<!-- help-ids: Timeline, operandi.anim.timeline, operandi.key.autoKey, operandi.key.set, operandi.key.items, operandi.key.transforms, operandi.key.apply, operandi.key.discard, operandi.time.play, operandi.time.range, operandi.marker.add ; template: tutorial ; since: 0.1.0 -->
# Animation basics

You set a value at one frame and another value at a later frame. Operandi moves
between them. Each value you set is a **key**.

## Move something

1. Press **5** for **Items** and select the item.
2. Click the clock at the right end of the [Mode bar](../interface/window.md). The
   timeline opens under the views.
3. On frame **0**, press **Shift+W**. This keys the item's position.
4. Click frame **48** on the timeline.
5. Press **W** for **Move** and drag the item. The second key is set for you.
6. Press **/** to play. Press it again to stop.

## Let Operandi set the keys

**Auto Key**, at the left of the timeline, has three settings:

| Setting | What it does |
| --- | --- |
| **Off** | You set every key. |
| **Animated** | Moving something that already has keys sets the next one. This is the default. |
| **All** | Every change sets a key. |

If an item jumps back when you change frame, its change wasn't keyed.

## Animate a light, a camera or a material

1. Select it.
2. In [Properties](../panels/properties.md), click the small circle beside a value.
   It turns red: that is a key.
3. Go to another frame and change the value.

Click a red circle to remove its key. [Channel status
lights](channel-status-lights.md) lists what the other colors mean.

## Change the timing

1. Drag the top edge of the timeline up until you see rows of keys.
2. Click a key, or drag a box around several.
3. Drag them left or right.

| To | Do this over the timeline |
| --- | --- |
| Copy and paste | **Ctrl+C**, go to a frame, **Ctrl+V** |
| Delete | **Delete** |
| Stretch or squeeze | Right-click and choose **Scale…** |
| Zoom | Scroll over the frame numbers |
| Show every key | **A** |
| Add a marker | **M** |

To make a move start slowly or stop suddenly, open the
[Graph Editor](graph-editor.md) with **F7**.

## Make it longer

A new scene is 120 frames at 24 frames a second, so five seconds. Change both in
[Time settings](time-settings.md).

## Save a movie

Choose **Animate > Playblast…** to record the view. See [Playblast](playblast.md).
For finished pictures, see
[Render an animation](../rendering/basics.md#render-an-animation).

## Keys

These work in **Items** mode, with the pointer over a 3D view.

| Key | What it does |
| --- | --- |
| **/** | Play or stop |
| **,** and **.** | One frame back or forward |
| **Shift+Up Arrow**, **Shift+Down Arrow** | First or last frame |
| **Control+Left Arrow**, **Control+Right Arrow** | Previous or next key |
| **Shift+W**, **Shift+E**, **Shift+R** | Key position, rotation or scale |
| **Shift+Y** | Key all three |

## Related

- [Time settings](time-settings.md)
- [Graph Editor](graph-editor.md)
- [Rigging basics](../rigging/basics.md)
