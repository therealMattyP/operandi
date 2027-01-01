<!-- help-ids: scene.open format:lxo ; template: concept ; since: 0.1.0 -->
# Opening LXO scenes

**File > Open…** reads `.lxo` scene files: their meshes, basic materials, animation, cameras, lights and rigs. The scene opens ready to play, with the same frame rate and time range it was saved with.

## What comes in

- **Meshes, locators and groups** keep their names, places and parents. Keyed items open with their keys, so a mesh that moves still moves.
- **Pivots.** An item's [pivot](../modeling/center-pivot.md) comes in with its position, rotation and keys, and the item turns and scales about it. Transforms made by Zero come in too.
- **Replicators** in newer LXO scenes (including versions 16 and 17) keep their point-source mesh and prototype mesh or group of meshes. **File > Import** links them to the newly imported items. Copies start at the source points with full density and no random offsets. The report lists missing, unsupported or ambiguous links so you can reconnect them in **Properties**. The legacy reader for LXO formats 2.x through 4.x imports geometry and leaves Replicators out.
- **Keys and curves.** Every keyed channel Operandi has becomes a key curve on that channel, with the same shape between keys, the same slopes and handle weights, stepped and linear segments, and the same behaviour before the first key and after the last (Repeat, Oscillate, Offset Repeat, Linear and the rest). Where Operandi would work a handle out differently, the handle comes in as **Manual** so the curve keeps its exact shape. A key whose in and out values differ comes in as two keys one tick apart.
- **Time.** The frame rate, the scene range, the playback range, the time display and the current time.
- **Cameras** with their lens, film back, clipping, depth of field and resolution settings, and **lights** of every type with their intensity, falloff, shadows, size, cone and colour. Keyed focal length, intensity, colour and cone angle play back.
- **ACS3 character rigs** come in as an **Auto Rig**, rebuilt from the scene's guides and counts. See [Auto Rig](../rigging/auto-rig.md#opening-acs3-scenes).
- **Joints and skins.** Joints come in as joints, and each skinned mesh gets a skin whose weight maps are named after their joints. The joints' setup values become the setup pose the skin binds to.
- **Custom channels** (user channels) with their type, label, limits, value and keys, so the sliders a rig is driven by are there before anything that reads them.
- **Constraints.** Position, rotation, scale, direction and path constraints, and dynamic parents, with their offsets and target weights. Open curves come in too, so a path constraint has its path.
- **Channel links and modifiers.** A channel driving another comes in as a link (or, between a rotation and a distance, as an Expression that converts degrees). A Channel Relationship comes in as a link in **Relationship** mode with its curve. Math (add, subtract, multiply, divide, min, max) and Expression modifiers come in as Operandi modifiers.
- **IK.** Two-bone IK and two-bar planar IK come in as two-bone IK; three-bar planar IK comes in as chain IK.
- **Materials in newer LXO scenes** keep their basic saved settings, including color and roughness. **Principled** materials stay Principled; the other shading models come in as **Physically Based**. In the **Shading** tab, the Shader Tree shows the imported material layers and their groups, including groups limited to a selection set. If a material's refractive index exceeds Operandi's limit, the import caps it at 10 and lists the adjustment in the report. Polygon material tags still come in from older scenes.
- **Texture layers in newer LXO scenes** come in where they were in the Shader Tree, with their **Effect**, **Blend Mode**, **Opacity**, **Invert** and **Enable**: **Image Map**, **Constant**, **Gradient**, **Noise**, **Cellular**, **Wood**, **Grid**, **Checker**, **Dots**, **Weave**, **Process** and **Occlusion**. Each brings its Texture Locator with its projection, position, rotation and size. Layers that shared a locator still share it, and a texture parented to an item or a group still follows it, size included.
- **Environments in newer LXO scenes** come in with their **Intensity** and their visibility switches, their **Environment Material** (**Constant**, **2 Color Gradient**, **4 Color Gradient** or **Overcast**) and the layers above it. An HDRI on an **Image Map** layer lights and surrounds the scene as it did in the file, whether its **Projection Type** is **Spherical** or **Light Probe**, with the rotation of its Texture Locator. With several environments, the one that was on top in the file is on top here.
- **Pictures** are looked for next to the scene file, then where the scene last saw them, then in the folders you added to the Preset Browser. If one can't be found, its layer comes in anyway and the report names the file. Keep a scene's pictures with it when you move it to another computer.
- **Vertex maps.** Weight maps, color maps (with or without alpha), vertex normal maps and relative morph maps come in with their values, including values that differ per polygon corner. Absolute morph maps come in as absolute morph maps.
- **Mesh Operations in newer LXO scenes** come in as steps of their mesh's Mesh Stack, in the order they run in the file, with their names, settings, keys on those settings and whether they are switched on. The mesh in the file is the Base Mesh; Operandi runs the steps when the scene opens, so you can keep editing any of them. Steps that read another mesh, such as **Boolean**, **Merge Meshes** or **Curve Extrude**, stay linked to it. So do clones of other meshes, bevels with a profile curve, and sweeps along a curve. The report names each setting and source that couldn't come in.
- **Selections and falloffs on Mesh Operations.** A step's selection rows come in as the rows of its own selection, in the same order, with their blend modes. **Linear**, **Radial** and **Weight Map** falloffs come in as falloff items on the step, with their place, size, keys, strength and invert.
- **Push** and **Bend** come in as steps of the Mesh Stack, in their place between the others. A Bend keeps its effector, so you can still move it.
- **Mesh Operations saved without an order.** Some files don't say in which order a mesh's operations run. They come in in the order they were made, and the report tells you to check them.
- **Morph Influences** come in as **Morph Influence** steps in their mesh's Mesh Stack, in their place between its Mesh Operations, with their name, morph map, **Enable**, **Strength** and **Use Local Transforms**, and keys on **Strength** and **Enable**. One whose mesh isn't in the file is left out, and the report counts it.
- **Selection sets.** Vertex, edge and polygon selection sets come in by name. A polygon that belongs to several sets is in each of them.
- **Hard edges** come in marked hard, so [shading breaks at them](../edge/split.md#hard-edges).
- **Edge weights** (the subdivision weights on a mesh's edges) come in as edge weights, from older LXO scenes (formats 2.x to 4.x) as well as newer ones, so a subdivided mesh keeps its creases. Subdivision weights on single vertices come in as vertex weights. Weights on edges no polygon has are left out, and the report counts them.
- **Channel sets** come in with their names, their channels in the same order, and the same set current, so the channel panel opens as it was. Whole items placed in a set, and channels Operandi has no equivalent for (such as a mesh's visibility), are left out.
- **Key sets** come in the same way, whole items included, with the same one current.
- **Actors, actions and poses** come in with their names, their items and channels, each action's keys, values and **Interpolation**, and the same action playing, so the [Actors, Actions and Poses row](../animation/actors-and-actions.md) under the timeline opens as it was. If an action has some straight and some curved channels, its keys are changed to match and **Interpolation** says **Curve**. An action's layers come in with their masks and their mute, solo and lock switches. A driven action keeps its drivers and their keys. Onion Skinning comes in with its settings, and so do the time markers of actors and actions.
- **Render pass groups** come in with **File > Open** and show in the **Render Passes** panel: each group with its name, its channels and items, and its passes in the same order with their names, their **Render** setting and the values each pass stores. Material settings a pass changes, such as a colour, come in as that material's channels. No pass is active when the scene opens, so it shows its base values; click a pass to switch to it. A pass that uses its own render camera brings that camera. Values on channels Operandi has no equivalent for are left out, and the report counts them.
- **The render camera** comes in, with its keys: each key cuts to another camera. See [Render Camera](../lights-cameras/basics.md).

## Big scenes

There is no set limit on how many parts, items or settings a scene file holds, so a CAD model with thousands of parts opens like any other. What counts is your computer's free memory. If Operandi says the scene is too big for it, close other scenes and apps and open the file again.

Data that belongs to a renderer plug-in doesn't stop a scene from opening.

## Exporting LXO

**File > Export > LXO Scene…** writes every vertex map with the meshes: UV, weight, color, vertex normal and morph maps (relative and absolute), vertex, edge and polygon selection sets, [hard edges](../edge/split.md#hard-edges), and edge and vertex weights. Maps keep their order. The export notes list anything that can't go into an LXO file, by name, such as a map type LXO has no kind for. A polygon selection set whose name contains a semicolon is exported, but LXO uses the semicolon to join set names, so it reopens as several sets (a set named `x;y` comes back as sets `x` and `y`); the notes say so. Nothing is left out without a note. A mesh keeps its [pivot](../modeling/center-pivot.md) and its [added and zeroed transforms](../panels/channels.md). When the mesh or an item above it has shear, they are combined into its Position, Rotation and Scale instead, so it is still in the right place, and the notes say so for added ones.

**Materials** go along with their basic settings: **Shading Model**, the color and amount of **Diffuse**, **Specular**, **Transparent**, **Luminous** and **Subsurface**, **Roughness**, **Metallic**, **Smoothing**, **Smoothing Angle** and **Double Sided**. So do the **Base Material** and the opacity and visibility of each material and its group. When you open the file in Operandi, the materials come back in the Shader Tree. A material group is named after its polygon material tag then. Textures, blend modes, groups inside groups and groups limited to one item are left out, and so are a material's other settings, such as **Refractive Index**. The export notes name each one.

## ACS3 characters and older samples

Use **File > Open…** for an ACS3 sample scene (`.lxo`) or a format 4.1 character preset (`.lxp`). The importer keeps mesh cages and their weight maps, and rebuilds recognized Biped, Retarget Biped, Quadruped, Rex and Car rigs using Operandi's Auto Rig. Bolo's skin uses the matching weight maps. Dog's proxy meshes follow their matching joints.

The import report lists unsupported rig modules, skipped instances and any maps or attachments that could not be matched. Save your imported character as an Operandi scene to keep editing it.

## What is left out

The import report lists everything it didn't bring in, by kind. The common ones:

- Morph values stored per polygon corner.
- Sculpt and multiresolution levels. The base mesh comes in, and the report names the layers whose sculpt levels were left out.
- **Some selections and falloffs on Mesh Operations.** A step whose selection or falloff can't come in arrives switched off, because without it the step would change the whole mesh. Give it a selection or a falloff in the Mesh Stack, then switch it on. The report counts these and says why. For falloffs they are the types other than **Linear**, **Radial** and **Weight Map**, and a radial falloff with Power or Gaussian decay.
- **Folders in the list of Mesh Operations.** Their steps come in at the folder's place, without the folder; if the folder was switched off, so are they. A **Normalizing Folder** averages the Morph Influences, Push and Bend steps in it; here they add up, and the report names it. Steps in a **Weight Container** come in switched off.
- **Some Bend and Push steps** come in switched off: one with a falloff of its own, or one that shares its influence with other meshes or limits it to part of the mesh. The report counts them.
- A gradient that was changed on a Mesh Operation, such as **Grow Weight** or **Jitter Weight**. The step keeps its own, and the report names it.
- **Some clones, bevels and sweeps** come in with small differences, and the report names them: copies on a scaled mesh, a clone that picks some of its sources by number, and a **Curve Extrude** of chosen edges, which arrives switched off. **Scatter Clone** scatters its copies to other places.
- Mesh Operations Operandi doesn't have. They keep their place in the Mesh Stack and do nothing.
- An item group as a source of **Merge Meshes**. The meshes in it are linked one by one instead, so meshes you add to the group later aren't merged by themselves. Its items that aren't meshes are left out, and the report says so.
- Deformers other than skins, most rig modifiers (including matrix blends, and Math's remainder and average), physics, particles and baked point caches.
- Texture layers made by plug-ins, texture types Operandi doesn't have, and layers that show a movie or an image sequence. Operandi never swaps in something that only looks similar. A **Process** layer or a layer mask that worked on one of these is left out too, so it doesn't change another layer instead.
- A few texture settings: **Random Offsets** with a strength, **Use Real World Size** and **Triplanar Blending Hardness**. The report counts the layers where the file had changed them.
- A layer mask nested in a mask, a group or a shader, where it does nothing, and a mask that a second layer shares: the lowest layer keeps it. Other [nested layer masks](../panels/shader-tree.md) come in inside the texture or material they mask.
- Gradients on a few inputs such as **Back Facing** and **Thickness**.
- Textures on lights.
- **Physically-based Daylight** and fog in environments. A daylight sky comes in as a **4 Color Gradient**.
- On an environment's picture: projection types other than **Spherical** and **Light Probe** (it is drawn as **Spherical**), repeats, picture rotation, and the position and uneven size of its Texture Locator. Picture adjustments such as **Gamma** are kept but not drawn on a sky yet, and so are gradients and patterns.
- Groups and masks inside an environment, and layers below its material.
- Keys on materials, textures and shader layers. They keep their saved values.
- Render pass groups when you use **File > Import** (use **File > Open** for them).
- Changes made at the current time without keying them, on keyed channels. The report says how many.
- Keys on added and zeroed transforms (the transforms themselves come in).

## Tips

- **Older scenes.** LXO files saved by older versions (2xx to 10) open too: their meshes, UV maps, material tags and parts. Data that plug-ins (renderers, importers) saved into a scene is left out, with one note per kind in the import report. The very first LXO files (version 202 and earlier) can't be read yet; re-save those in a newer version. If an older scene still won't open, the message says what went wrong and where. Please report it with the file attached (**Help > Report Bug or Idea…**) so support for older scenes can improve. As a last resort, re-saving it from version 16 or 17 lets it open.
- A rig's custom channels (the sliders that drive it, such as an arm angle or landing gear) are on the **User Channels** tab of the item that holds them, usually the rig's top locator. Drag a slider to pose the rig; with Auto Key on, the change is keyed.
- An imported two-bone IK chain bends to the side its setup pose bends. If the knee points the wrong way, set a pole target on the IK. A three-bar chain shares its bend the way Operandi's chain IK does, which can differ from the original.
- **File > Open** and **File > Import** both bring the animation in. Import adds the file's items to your scene, and the status line names any Shader Tree layers that stayed out; if your scene has no keys yet, it also takes the file's frame rate and time range.
- **File > Import** adds the file's environments below your scene's own, so your sky stays. To see the imported one, turn off the eye of your own environment in the Shader Tree. **File > Open** shows the file's own sky.
- **File > Import** adds tagged material groups when the current scene has no material for those tags. **File > Open** opens the source materials in their own scene, including the Base Material.
- Open the **Graph Editor** to see the imported curves; handles that came in as **Manual** show it in their slope type.
