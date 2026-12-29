<!-- help-ids: operandi.actor.new, operandi.actor.current, operandi.actor.rename, operandi.actor.delete, operandi.actor.add, operandi.actor.remove, operandi.actor.key, operandi.actor.selectItems, operandi.actor.selectChannels, operandi.actor.query, operandi.action.query, operandi.action.new, operandi.action.activate, operandi.action.rename, operandi.action.duplicate, operandi.action.import, operandi.action.clear, operandi.action.delete, operandi.action.interpolation, operandi.action.offset, operandi.action.autoFit, operandi.action.move, operandi.actorPose.store, operandi.actorPose.activate, operandi.actorPose.set, operandi.actorPose.update, operandi.actorPose.add, operandi.actorPose.remove, operandi.actorPose.rename, operandi.actorPose.duplicate, operandi.actorPose.delete, operandi.actionLayer.new, operandi.actionLayer.activate, operandi.actionLayer.rename, operandi.actionLayer.duplicate, operandi.actionLayer.delete, operandi.actionLayer.mute, operandi.actionLayer.lock, operandi.actionLayer.solo, operandi.actionLayer.enable, operandi.actionLayer.mask, operandi.actionLayer.clearMask, operandi.actionLayer.clear, operandi.actionLayer.selectEdited, operandi.actionLayer.selectMasked, operandi.actionLayer.bake, operandi.drivenAction.set, operandi.drivenAction.remove, operandi.drivenAction.keyForward, operandi.drivenAction.keyReverse, operandi.drivenAction.enable, operandi.drivenAction.disableAll, operandi.drivenAction.selectDrivers, operandi.onionSkin.add, operandi.onionSkin.remove, operandi.onionSkin.set, operandi.onionSkin.show, operandi.onionSkin.addMarker, operandi.view3d.showOnionSkins ; template: panel ; since: 0.1.0 -->
# Actors, actions and poses

An **actor** is a group of items you animate together, such as a character. An **action** is one version of its animation: a walk, a run, an idle. Pick an action and the actor plays it. A **pose** is one stored set of values, such as a fist or a smile, that you can key again anywhere.

All three are in a row under the timeline. It shows in the **Animate** layout, and in every layout once the scene has an actor.

## Make an actor

1. Select the items.
2. Choose **Actors > New Actor…**, type a name and press Enter.

## Make an action

1. Pick the actor in the list next to **Actors**, or select one of its items.
2. Choose **Actions > New Action…** and type a name.
3. Turn on **Transfer** to move the keys the actor already has into the action. Leave it off to start empty.
4. Press Enter, then animate as usual.

An action keeps only what you change in it. Anything else shows the animation you made with **(none)** picked, or the setup pose.

## Switch actions

Pick one in the list next to **Actions**. **(none)** shows the animation outside every action.

Several actors can play at once, each with its own action.

The [Shots](../rendering/shots.md) panel can pick an action per shot.

## Reuse an action

- **Actions > Duplicate…** makes a copy you can change on its own.
- **Actions > Import From** copies an action from another actor. The two need the same hierarchy; the names can differ.

## Store and set a pose

1. Pose the actor.
2. Choose **Poses > Store Pose…** and type a name.
3. In **Source Items**, choose the whole actor or the selected items.
4. In **Source Channels**, choose what to store: **Edited** (channels that aren't at their setup value), **Animated** (channels with keys) or **All**. Turn on **Transforms Only** to leave out everything but position, rotation and scale. Press Enter.
5. Go to another time, pick the pose in the list next to **Poses**, and click **Set**.

**Set** puts a key on every channel the pose holds, in the action that is playing. Poses belong to the actor, so every action can use them.

> On a channel with no other keys, the pose's key is the only one, so its value shows at every time.

## Change an action with layers

A **layer** holds changes on top of an action. The action's own keys stay as they are, so you can mute the layer or delete it at any time.

1. Pick the action, then open **Layers** beside it.
2. Click **New Additive Layer** to nudge what is there, or **New Override Layer** to replace it.
3. Go to a time and move something. The change goes into the layer.

The timeline and the Graph Editor show the active layer's own keys. In an additive layer those are the differences, not the full values.

An override layer replaces every channel of the action at first, and shows the setup pose until you change something. To replace only an arm, select the arm's items and choose **Mask > Selected Items**.

A layer can only change channels the action has. To animate a new channel, untick **Layers Enabled**, key it in the action, and tick it again.

## Play an action from a channel

A **driven action** plays from a percentage channel, its **driver**: 0% is the action's first key, 100% is its last. Use it to blink or wave again and again over a walk, without copying keys.

1. Pick the action and choose **Actions > Driven > Set Driven Action**.
2. Go to the frame where it should start and choose **Driven > Key Forward**. **Key Reverse** plays it backwards.
3. Repeat step 2 for every time it should play. Each one adds a driver: Driver, Driver1, Driver2.
4. Pick another action, or **(none)**, and press Play.

To change when or how fast it plays, choose **Driven > Select Drivers** and move the driver's keys in the timeline or the Graph Editor. A driver needs two keys before it plays anything.

A driven action wins over the active one on the channels it holds, so those channels can't be edited while it plays them. Untick **Driven > Enabled** to edit them. Before its first start a driven action holds its first pose, and after its end it holds its last.

Where two driven actions overlap, the higher one in the list plays. Change the order with **Move Up** and **Move Down**.

> The keys of the driver play the action. A channel link into a driver doesn't yet.

## See earlier and later times at once

**Onion skins** are see-through copies of the actor at other times, drawn in the 3D view. Use them to judge spacing and arcs without scrubbing back and forth.

1. Pick the actor and an action.
2. Click **Onion Skins** at the end of the row, then **Add Onion Skinning**. One earlier copy appears in green and one later copy in blue.
3. Set how many copies you want with **Before** and **After**, up to five each way.

**Copies At** picks the times: every few frames (**Frame Step**), the action's **Keys**, or **Time Markers**. For the last one, click **Add Marker to Actor** or **Add Marker to Action** at each time you want. The scene's own markers don't count.

The copies hide while you play or scrub, and they never show in renders or preview movies. With the action on **(none)** there are none.

> See no copies? They show in the active view only until you set **In** to **All Views**, and each view can switch them off in **Viewport Properties** (press **O** over the view) with **Show Onion Skins**.

## Actors menu

| Entry | What it does |
| --- | --- |
| **New Actor…** | Makes an actor from the selected items, the selected channels, or nothing |
| **Rename…**, **Delete…** | Deleting an actor deletes its actions and poses. The items stay |
| **Add Selected Items**, **Remove Selected Items** | Removing an item deletes its animation from every action and pose of the actor |
| **Add Selected Channels**, **Remove Selected Channels** | The same for single channels |
| **Select Items**, **Select Animated Channels** | Selects what the actor holds |

**Key Actor** (the figure with a key, after the actor list) sets a key at the current time on every animated channel of the actor, whatever is selected.

## Actions menu

| Entry | What it does |
| --- | --- |
| **New Action…**, **Duplicate…**, **Rename…** | Makes, copies or renames an action |
| **Import From** | Copies an action from another actor |
| **Interpolation** | Plays the whole action as **Curve**, **Linear** or **Stepped**. The keys don't change |
| **Offset…** | Moves every key by a number of frames |
| **Auto Fit** | Picking an action sets the time range to its first and last key |
| **Driven** | Plays the action from a channel: **Set Driven Action**, **Key Forward**, **Key Reverse**, **Select Drivers** and **Remove Driven Action**. **Enabled** switches this action's driving, **Disable All** the whole actor's |
| **Move Up**, **Move Down** | Changes the action's place in the list |
| **Clear…** | Removes every key and value, and keeps the empty action |
| **Delete…** | Removes the action |

## Poses menu

| Entry | What it does |
| --- | --- |
| **Store Pose…** | Stores the values showing now as a new pose |
| **Update** | Gives the pose the values its channels have now |
| **Duplicate…**, **Rename…**, **Delete…** | Copies, renames or removes the pose |
| **Add Selected Items…**, **Remove Selected Items** | Changes which items the pose holds |

## Layers menu

| Entry | What it does |
| --- | --- |
| **Layers Enabled** | Off, the action plays and is edited without its layers |
| The list | The top layer comes first. Click a name to edit that layer |
| **Mute**, **Solo**, **Lock** | Silences the layer, plays only this layer over the action, or refuses edits to it |
| **New Additive Layer**, **New Override Layer** | Adds a layer on top. Its type can't be changed later |
| **Duplicate**, **Rename…**, **Delete…** | Copies, renames or removes the active layer |
| **Mask** | Limits an override layer to the selected items or channels |
| **Select** | Selects what the layer changes, or what its mask holds |
| **Clear** | Removes the layer's changes: all, or those of the selected items or channels |
| **Bake Selected Items** | Puts what plays into the action, with a key on every frame, and takes the selected items out of the layers |

## Onion Skins popover

**Show** and **In** apply to every scene you open. The rest belongs to the actor and is saved with it.

| Setting | What it does |
| --- | --- |
| **Show** | Copies of no actor, of the active actor, or of every actor that has onion skinning |
| **In** | The active view, or all of them |
| **Show Copies** | Hides this actor's copies and keeps its settings |
| **Copies At** | **Frames**, **Keys** or **Time Markers** |
| **Before**, **After** | How many earlier and later copies |
| **Frame Step** | Frames from one copy to the next, when **Copies At** is **Frames** |
| **Color Before**, **Color After** | The copies' colors |
| **Opacity**, **Opacity Step** | How solid the nearest copy is, and what each further one loses. None gets below 10% |
| **Gray Step** | How far each further copy goes toward gray |
| **Meshes**, **Other Items** | Which items get copies: **None**, the **Selected** ones or **All**. Other items are locators, cameras and lights; their copies look like the item itself |
| **Lazy Update** | Works the copies out again when a drag ends. Off, they follow the drag, which is slower |
| **Remove Onion Skinning** | Takes the settings off the actor |
