<!-- help-ids: Channel Haul, tool.set channel.haul, operandi.channel.haulAssign, operandi.channel.haulClear, operandi.channel.setValues ; template: tool ; since: 0.1.0 -->
# Channel Haul

Channel Haul changes the selected channels when you drag in a 3D view, with the mouse button and direction you chose for each channel in the Channels panel.

## How to use

1. In the [Channels panel](../panels/channels.md), press a mouse button on a channel's **Haul** cell and drag sideways or up and down. In the [Properties panel](../panels/properties.md), click a row's name to pick its channel (**Shift**-click picks a run of rows, **Control**-click adds or removes one; on a Mac, **Command**-click does too). A picked row shows a small mouse at its left edge that works the same way. This goes for Position, Rotation, Scale and other numbers, and for every number row of a Mesh Stack operation (a generator's Size or Segments, a deformer's Angle). That button and direction now belong to the channel, the channel is selected, and Channel Haul turns on.
2. To turn the tool on or off without assigning, press **C** over a 3D view. Pressing **C** also opens the Channel Haul panel at the bottom of the 3D view: each channel the tool will change, with its mark and name on the left and its value on the right. The panel is see-through so you can watch the model behind it; set how solid it is under **Preferences > Display > Tool Handles > Channel Haul > Panel Opacity** (60% to start). Drag a value there, or click it and type a new one. A value you've changed gets a yellow dot at its right; click the dot to put the value back. You can drag the panel by its top strip, and it opens there next time. It closes when the tool turns off, and the status line reads **Channel Haul [Snap: OFF]** (or ON) while the tool is on. **Q** and **Esc** turn it off, like any tool. Starting another tool also turns it off, and Channel Haul replaces the tool that was open.
3. Drag in a 3D view with the assigned button and direction. The channels change as you drag, and a box next to the pointer lists them with their values (the first six, then how many more).
4. Hold **Shift** to change them ten times faster, or **Control** (**Option** on a Mac) ten times slower. Press the key after the mouse button goes down; the speed changes from then on, without a jump.
5. Release to finish. The whole drag is one undo step, and a drag that ends where it started adds none. **Esc**, switching away from the window, changing the time or running a command during a drag cancels it and puts the values back.

A selected channel with no assignment uses the left button, sideways. An explicit assignment gives the channel one button and one direction. Begin the drag in that direction. For example, with an up-and-down assignment, a sideways drag with a little vertical drift leaves the value alone. Your assignments are saved with the scene and come back when you select the item again.

While the tool is on, clicks in a 3D view do not select, and a left or right button with nothing assigned does nothing. The middle button keeps its usual view gestures unless a channel uses it. Navigation works as always. Turn the tool off to pick things again.

Locked channels, channels driven by a rig and channels of locked items are left out of a drag.

## Which channels change

A drag changes:

- the channels you selected in the Channels panel, and
- every channel with its own assignment on the items you selected.

Tool Properties and the Channel Haul panel list them while the tool is on, each with its mouse mark, its name and its value. Point at a name to see its button and direction.

## Changing or clearing assignments

Click a **Haul** cell (or the mouse at a Properties row's left edge), with the left or the right button, for the menu:

| Entry | What it does |
|---|---|
| One of the six buttons and directions | Gives the channels in that row that button and direction, as a drag on the cell would. The ticked one is theirs now; picking it again clears it. |
| **Clear This Hauling Assignment** | Takes the choice away from the channels in that row. |
| **Clear All Hauling Assignments** | Takes the choices away from every channel of the items the panel shows. |

Each is one undo step. If a cleared channel is still selected, it goes back to the default left-button sideways drag. Hover over its **Haul** cell to see why the mouse mark is still there. Deselect the channel to stop hauling it while keeping Channel Haul on.

Deleting an item or a user channel removes its choices. A user channel you create later under the same name starts with none. Duplicating an item gives the copy the same choices.

## Properties

| Name | What it does | Default |
|---|---|---|
| Channel list | The channels a drag would change now, with each one's value. Drag a value to change it, or click it to type one (one undo step either way). Make button and direction choices with the Haul cells. | Empty until channels are selected |

## Tips

- Set the left button sideways on a few channels and the right button up and down on others, then one drag per button moves them all.
- A scene saved with hauling choices needs a build that knows them; an older build says the file was saved by a newer version instead of dropping them silently.

## Related

- [Channels panel](../panels/channels.md)
- [Channel panel](channel-panel.md)
- [Channel status lights](channel-status-lights.md)
