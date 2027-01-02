<!-- help-ids: Preferences ; template: panel ; since: 0.1.0 -->
# Preferences

**Preferences** (**System > Preferences…**, **Ctrl+,**) holds the settings
that are yours rather than the scene's: they apply to every scene and are
kept between sessions. On a Mac it is in the application menu,
**Operandi > Preferences…**, and in **Edit > Preferences…** instead.

![The Preferences window on its Input page](../images/panel-preferences.png)

## Search

Type in the box beside the magnifying glass, at the top of the window, to
find a setting without knowing its page. The list shows the settings from
every page whose name has all the words you type, and you can change them
right there. Click a page's name in the list to go to that page. **Esc** or
**×** clears the search.

**Reset Panel** works on one page, so it is off while you search.

## Pages

| Group | Pages |
|---|---|
| **Input** | **Remapping**, **Selection**, **Distance Units**, **Grid and Work Plane**, **3D Mouse** |
| **Display** | **Colors**, **Tool Handles**, **3D Information Overlays** |
| **Defaults** | **Application**, **Auto-Save**, **Mesh Items**, **UI**, **Tool Settings**, **Scene Save/Export**, **Default Tools** |
| Others | **File I/O**, **Node Graph**, **Rendering**, **Images & Painting** |
| **Kits** | One page for each kit that is on and has settings of its own. The group is missing when no kit has any. |

On the **File I/O** page, **Smooth Shape** decides how exports write smoothed
meshes. See [Exporting a smoothed mesh](../edit/subdivide.md#exporting-a-smoothed-mesh).

The **Input** page sets **Mouse Navigation** (which mouse gestures orbit,
pan and zoom; the rows under it show the current ones), opens the **Input
Map...** to change keys, and sets up a pen tablet.

On the **Display** page, **Items Over Card Memory** chooses whether
meshes that exceed the viewport's memory budget appear as boxes or are
hidden. Under **Advanced**, **Limit Card Memory** defaults to **Auto**.
Hover over the setting to see the current Auto limit in GB when available.
Choose **Manual** to enter a **Card Memory Limit** in GB. Use **0 GB** in
Manual mode to use the driver's budget. See [Big scenes](../interface/big-scenes.md).

**Viewport Fit Factor**, also on the **Display** page, sets how much room
**Fit** leaves around what it frames: 1 is snug, 1.5 is where it starts.

**3D Information Overlays**, also under **Display**, picks the lines of text
at the lower right of each 3D view, such as the selection and the grid's
spacing. **Live Renderer Progress** adds one for views drawn by Cycles, Storm
or another live renderer. It is off to start with.

| The line says | When |
|---|---|
| **Cycles: Updating** | The view or the scene is still changing. |
| **Cycles: 9 of 16 samples · 2 s** | The picture is refining. What it says is up to the renderer; one that says nothing shows **Drawing**. The seconds count from your last change. |
| **Cycles: Finished · 4.1 s** | The picture is as good as it gets, and how long that took. |

The text changes while the picture refines, which can distract, and
screenshots of the view include it.

### Grid and Work Plane

**Input > Grid and Work Plane** has two groups. **Grid and Work Plane
Settings** in the [Work Plane panel](../interface/work-plane.md#settings) opens it too.

| Setting | What it does |
|---|---|
| **Grid Type** | **Dynamic** changes the grid's spacing as you zoom. **Fixed** keeps one spacing. |
| **Size** | The fixed grid's spacing, 0.1 m to start with. Greyed while the grid is **Dynamic**. |
| **Preferred Plane** | The plane the automatic work plane leans toward or is locked to. Greyed while **Preferred Plane Bias** is 0% and **Lock Preferred Plane** is off. |
| **Preferred Plane Bias** | How strongly it leans. At 0% only the view decides. |
| **Lock Preferred Plane** | The automatic work plane stays on the preferred plane whatever the view. |
| **Locked Plane Offset** | How far the locked plane sits from the origin. |
| **Plane and Grid Increments** | The sizes a **Dynamic** grid steps through as you zoom, repeated for every power of ten. **10, 20, 50**, the one it starts on, gives 0.1, 0.2, 0.5, 1, 2, 5 m and so on. |

### Your own mouse navigation

Pick **Custom** under **Mouse Navigation** to choose the mouse button and
modifiers for each of **Orbit**, **Pan**, **Zoom**, **Roll**, **Look
Around**, **Pan Up/Down** and **Box Zoom**. Custom starts as the preset you
were using, so change only what you want. **None** gives an action no
mouse gesture. A custom gesture needs exactly its modifiers: **Alt +
Left** doesn't also start with **Alt + Shift** held. A plain left click
always selects and drives tools, so it can't navigate. When two actions
share a gesture, an orange line says which one wins.

The UV view uses the selected preset's **Pan** and **Zoom** bindings.
The native preset has its own UV gestures. See [Navigating the UV
view](../uv/selecting-uvs.md#navigating-the-uv-view).

### Mouse actions

The **Mouse Actions** section on the **Input** page (folded until you
click its bar) sets which mouse
button and modifiers do everything else in the 3D views:

- With no tool active: **Select**, **Add to Selection**, **Remove from
  Selection** (left click, with Shift, with Ctrl), **Lasso**, **Lasso
  Add**, **Lasso Remove** (right drag, with Shift, with Ctrl) and **Lasso
  Through**, **Lasso Through Add**, **Lasso Through Remove** (middle drag,
  which also picks what's hidden behind surfaces).
- While a tool is active: **Tool: Main**, **Tool: Alternate** and **Tool:
  Middle**, the tool's left, right and middle buttons. Other modifiers you
  hold still reach the tool, so with **Tool: Alternate** on **Shift +
  Left**, **Ctrl + Shift + Left** is the tool's Ctrl + right drag.

Once you move an action, its old gesture does nothing, unless you give it
to another action. **None** gives an action no mouse gesture. Navigation
comes first: a gesture that orbits, pans or zooms never reaches these
actions, and an orange line says so, as it does when two actions share a
gesture (the one higher in the list wins). On a Mac, Cmd + click still
opens the modelling menu. **Reset Mouse Actions** puts every action back.
These affect the 3D views; the UV view, the Schematic and the panels keep
their usual mouse buttons for now.

## Selection highlight

The **Highlight** section of the **Selection** page sets how the
selection looks in the views:

- **Selection Style**: **Fill + Wires** (the default) covers selected
  polygons with a fine pattern of dots in the selection colour and draws
  their wire. The material, with its images and patterns, stays visible
  between the dots, in the 3D view and in the UV view. The **Advanced**
  style has twice as many dots. In Item mode, selected items fill with the
  selection colour when **Item Highlight** includes Style.
  **Wires Only** draws just the wire.
- **Selection Fill Opacity**: how strong the dots (or an item's fill) are.
  100% (the default) is the full selection colour; lower values let the
  surface show through them too. Greyed with **Wires Only**.
- **Item Highlight**: how a selected item shows in Item mode.
  **Outline** (the default) draws only the item's outer silhouette in the
  selection colour: no tint, and the edges inside it keep their usual
  colour. The item under the pointer gets the same outline in the
  rollover colour. **Style** brings back the tint and selection wire set
  by **Selection Style** and **Selection Fill Opacity**; **Outline +
  Style** draws both. Vertex, Edge and Polygon modes are not affected. Two
  selected items that touch on screen share one outline.
- **Hidden Selection Opacity** (called *Transparency: Selection* before):
  how much of the selected points, edges and polygon outlines shows where
  a surface hides them, so you can see what is selected without turning
  the view. It starts at 50%; 0% hides them, 100% draws them as strongly
  as in front. It doesn't make the meshes themselves see-through. A very
  large selection on one mesh (over four million edges of selected
  polygons) shows only where it is in sight: hidden, that many lines
  would be a flat tint, and drawing them slows the view a great deal.

Each view can also turn the fill off on its own with **Show Selected
Filling** in Viewport Properties.

## Free Orbit and Free Cursor

Two mouse options on the **Remapping** page, both off at first. Each
applies to every view.

- **Free Orbit**: orbiting up or down keeps going over the top and all the
  way round, instead of stopping just short of looking straight down or up.
  Past the top the view is upside down. A view looking through a camera or
  a light still stops.
- **Free Cursor**: while you drag in a view, the pointer jumps to the
  opposite edge when it reaches one, so the drag never runs out of room.
  It works for orbit, pan, zoom, tool handles and the drags that change a
  value; selecting, drawing and brush strokes stay under the pointer.

## Orbit Momentum

**Orbit Momentum** on the **Remapping** page, on at first: orbit with
**Option+Command** + left drag (Mac), let go while the mouse is still
moving, and the view keeps turning the same way, slowing down until it
stops, as if you had thrown it. Hold the mouse still for a moment before
letting go and the view stops where it is. A plain **Option** orbit always
stops when you let go. Any
click, key or **Esc** stops a turning view at once. Views looking through
a camera or a light don't keep turning. Turn the option off and every
orbit stops the moment you let go.

## Smooth Navigation

**Smooth Navigation** on the **Remapping** page, on at first, lets a turn
of the mouse wheel glide the 3D and UV views into place over a few frames.
Turn it off and each wheel turn lands at once: the view stops dead where
the wheel puts it. The zoom is the same either way; only the glide goes.

## Trackball Rotation

**Trackball Rotation** on the **Remapping** page, off at first, makes
orbiting turn the view freely about its own axes instead of around the
world's up direction. The first time you orbit a 3D view, a small note at
the bottom of the view asks **Try Trackball Rotation?**: **Turn On** turns
it on, **No Thanks** keeps the usual orbit. The note goes by itself after
17 seconds and never comes back.

## Distance Units

**Input > Distance Units** sets how distances show in fields and which
unit a number typed without one is in (**Default Unit**). You can always
type another unit: `80 um`, `2.35 km` or `3 ft` are turned into the
scene's own units.

With **SI** or **Metric**, turn on **Automatic Unit** to show each
distance in the unit that reads best instead of always the **Default
Unit**: 250000 m shows as **250 km**, 0.5 m as **50 cm**, 4.5 mm as
**4.5 mm**. A number you type without a unit is still in the **Default
Unit**. **English** already picks inches or feet by **Inch Scale
Cutoff**.

## Pen tablet

On the **Input** page, the **Pen Tablet** section sets the **Pressure
Curve**, the **Eraser End** and whether **Pressure Sets Brush Size**.

Pen pressure works on macOS and Windows, and on Linux in an X11 session.
On Windows the tablet driver's Windows Ink setting must be on. In a Linux
Wayland session Operandi doesn't read the pen's pressure yet, so every
stroke is at full pressure.

## 3D Mouse

The **3D Mouse** page sets up a 3D mouse (a puck with a cap you push and
twist). Twist and tilt the cap to orbit, push it sideways or lift and
press it to pan, and push it away or pull it toward you to zoom. The view
under the pointer moves.

- **Cap Pushes** and **Cap Turns** show, while a device is connected, how
  far the cap is pushed and turned right now, from -100 to 100. If a
  number stays at 0 however you move the cap, Operandi isn't receiving
  that motion from the device.
- **Zoom With** picks the push that zooms Perspective and Orthographic
  views. **Push/Pull** (the default) zooms as you push the cap away or
  pull it toward you, and lifting pans up and down. **Lift/Press** swaps
  them: lift the cap to zoom in, press it to zoom out, and push it away
  or pull it back to pan up and down. Top, Front and the other fixed
  views always zoom with Lift/Press.
- **Speed**, **Dead Zone**, **Motions**, **Roll with Sideways Tilt** and
  the **Invert** rows change how far, how soon and which way the view
  moves; **Buttons** gives each puck button a shortcut.

On Windows Operandi reads the device directly, so the 3D mouse maker's own
settings app doesn't change how the view moves in Operandi. Use this page
instead.

## Color schemes

**Display > Colors** lists every color you can change. The **Scheme** menu
swaps in a whole set at once: **Steel** (the default), **Slate Blue**,
**Fog**, **Classic Grey**, **Gradient Sky**, **Charcoal**, **Midnight** and
**None More Black** recolor the whole interface. **Hazy Gray** gives every
3D view (Perspective, Top/Front/Side and UV alike) a dark neutral grey
background with a black grid, plus its own wire, handle,
rollover and topology colors, and pairs it with a classic interface:
mid-grey panels and light blue-grey lists with black names. **Pewter**
gives the views a lighter neutral grey background with the same classic
interface. **Save to Scheme…**,
**Export…** and **Import…** keep and share your own sets.

Selected vertices, edges and polygons are the same orange in every scheme.
To use another color, change **Selection**; **Selection Fill** follows it
until you give it a color of its own. **Accent**, the color of buttons that
are on, is separate and differs from scheme to scheme.

Two sections color the weights you see on a mesh:

- **Falloff Range** is for falloffs. **Cool** is where the falloff has no
  effect, **Warm** where it has full effect. Until you change them, **Cool**
  leaves each mesh its own color (the swatch, and the dots in wireframe
  views, show the **Solid** color) and **Warm** follows **Selection**.
  **Hazy Gray** and **Pewter** set their own pair.
- **Weight Maps** is for weight maps: **Zero**, **Positive** (a weight of
  100%) and **Negative** (-100%). They start grey-green, red and blue.

**Lit Button Transparency** sets how see-through the accent color is on
buttons that are on, so their icons stand out. It starts at 25%. At 0% a lit
button is filled with the solid accent; higher values let more of the normal
button color through, up to 90%. The thin rim round a lit button always
stays solid, and its text turns dark or light by itself when it would be
hard to read. The setting applies to every color scheme and shows as you
change it. If your own scheme has light buttons, a low value keeps lit ones
easier to spot. **Reset Panel** puts it back to 25%.

To find one color quickly, type in the **Filter colors** field above the
list. The list keeps only the colors whose name or section has every word
you typed, in any order and ignoring capitals: `curves` finds **Curves**,
`handles` shows the whole Handles section, and `fill sel` finds
**Selection Fill**. Folded sections open while they hold a match. The **×**
in the field (or deleting the text) brings the whole list back.
**Reset Section** shows only while a section's every color is listed, so
it never resets colors you can't see. The field starts empty each time
Preferences opens.

## Color Management

At the top of the **Rendering** page, **Default OCIO Config** picks the
color configuration new scenes start with. Each scene keeps its own
choice when you save it, so changing the preference never changes a scene
you already made.

- **Standard (sRGB)** (the default): the usual sRGB look, the same
  picture Operandi has always shown.
- **ACES CG** and **ACES Studio**: the ACES configurations built into
  Operandi. Nothing extra needs installing.
- **Custom File...**: pick an OCIO configuration file (`.ocio` or
  `.ocioz`) of your own.

If the `OCIO` environment variable is set when Operandi starts, it wins
over both the preference and the scene: the row is greyed out and says
so. Today the configuration drives how **OCIO** views show color (see
[View through OCIO](../interface/viewport-shading.md#view-through-ocio)).
It doesn't change your renders or the color numbers you type: Cycles
always renders in linear color, whichever configuration you pick.

**Affect System Color Dialog** (on by default) decides which numbers the
system color dialog (macOS Colors panel, Windows color dialog) shows. On,
it shows the same display (sRGB) values as Operandi's color fields. Off,
it shows the raw linear numbers Operandi stores.

## Render Device

On the **Rendering** page, under **Final Rendering**. **Render Device**
picks what Cycles renders on: final renders, the Preview and material
thumbnails alike. It is a preference rather than a render setting
because it belongs to your computer, not the scene.

- **Automatic** (the default): the best graphics card in the computer.
  A graphics card built into the processor is skipped, because it is
  often slower than the processor itself. With no other card, Cycles
  uses the CPU.
- **CPU**: always the processor. Pick this when your graphics card turns
  out slower than your CPU, or when it runs out of memory on big scenes.
- **Graphics Card**: the best graphics card, built-in ones included.
  With no graphics card at all, Cycles still uses the CPU.

"Best" means a card of its own before a built-in one, then an NVIDIA RTX
card, then the card with the most processing units. On a Mac there is
only one graphics card, so **Automatic** and **Graphics Card** both use
it.

**Use Every Graphics Card** (on by default) lets a computer with more
than one graphics card split each render between them, which makes it
faster. Cards join the best card only when they are the same kind:
with two NVIDIA RTX cards both render, but an NVIDIA card and an AMD
card don't mix, and the CPU never joins. Each card holds the whole
scene, so the smallest card's memory is the limit. Turn it off to keep
one card free, for example the one driving your screens. It is greyed
out while **Render Device** is **CPU**. The Render window's **Device**
statistics then read like "2 x NVIDIA GeForce RTX 4090 (OptiX)".

**Denoiser** picks what cleans up a render's noise when a Final Color
output's **Denoising** is on. **Automatic** (the default) uses OptiX on
a computer with an NVIDIA RTX card and Open Image Denoise everywhere
else. **OptiX** is listed only on computers that have it.
**Denoise on Graphics Card** (on by default) denoises on the render's
graphics card, which is much faster; turn it off to denoise on the
processor and keep graphics memory free for big scenes. It is greyed
out while **Render Device** is **CPU**.

If a graphics card fails partway (a driver too old, not enough memory),
Cycles finishes on the CPU and stays there until you restart Operandi.
The Render window's **Device** statistics show what rendered each
picture. When you chose **Automatic** or **Graphics Card** but the
picture rendered on the CPU anyway, the device name is followed by the
reason, for example "(no graphics card Cycles can render on)". That
means this copy of Operandi has no support for your card, or the card
failed: check that your graphics driver is up to date, and report it
if it keeps happening.

## Renderer Libraries

On the **Rendering** page. Some renderer kits connect software you
install yourself: the **Arnold kit** needs Arnold. For each
such kit that is on, this section has a **<name> Folder** row (**Arnold
Folder**) showing where Operandi found it, with:

- **Choose...**: pick the folder yourself (the one with `bin` in it).
  The folder panel shows folders only, not files. Picking the folder the
  library sits in (`bin` or `lib`) works too: Operandi uses the folder
  above it.
- **Automatic**: forget your choice and look in the usual install places
  again.
- A note with the version found, or what's wrong ("wasn't found", "has
  no bin/libai.dylib", or a version other than the one the kit was
  built for).

**Get Arnold Kit…** downloads and installs the Arnold kit when it isn't
installed yet. It gets only the kit; Arnold itself comes from Arnold's download site.
See [Rendering with Storm (Hydra)](../rendering/hydra.md#arnold).

**Get 3Delight Kit…** does the same for the 3Delight kit, which adds a
**3Delight Folder** row once it's installed. 3Delight itself is a free
download from its maker. See [Rendering with Storm
(Hydra)](../rendering/hydra.md#3delight).

## Mesh Stack updates during drags

Mesh Stacks update as results are ready while you drag a falloff, a handle,
or a stack value. On a heavy stack, each completed result is shown and then
Operandi evaluates the latest drag position. To wait until you release
the pointer, enable **Preferences > Defaults > Mesh Items > Defer Mesh
Stacks During Interaction**.

## Tool drag feel

**Display > Tool Handles > Tool Drags** sets how every drag that changes
a number in the 3D view feels: a tool's drag away from its handles
(Bevel, Edge Bevel, Extrude, Shift, Push ...), right and middle drags
that haul a value, Channel Haul, and Spike, Bridge and Polygon
Reduction drags. Nothing changes until the drag has moved a few pixels
and picked its direction.

- **Vertical Drag Boost** (1.75×): moving the mouse forward and back is
  harder than left and right, so up/down travel counts this many times.
  Set 1 for an even feel.
- **Drag Slip Tolerance** (40 px) and **Drag Slip Angle** (20°): on
  tools where left/right and up/down change two different values
  (Bevel's Inset and Shift, Edge Bevel's Width and Mitering Offset), the
  direction you start in is the main one. The other direction is
  ignored while the pointer stays within 20° of the main direction, or
  within 40 px near the start, so the drift of a long sweep no longer
  adds Inset or a miter by accident; a real diagonal still changes both.
  Set both to 0 to turn it off.

## Node Graph

**Node Graph** holds what the [Schematic](../rigging/schematic.md) starts
new graphs with:

- **Default Flow > Rig Flow**: whether a new rig page runs left to right
  (**→ Horizontal**, the default) or top to bottom (**↓ Vertical**).
- **Default Nodes > Rig Nodes**: whether a new rig page draws its nodes
  **Compact** (the default) or **Expanded**.
- **Arrange > Safe Zone**: the smallest gap Arrange leaves between two
  nodes (24 by default); the **Gap** field next to **Arrange** in the
  Schematic's toolbar sets the same value.

Each page keeps its own flow and node display once it is made: change
them with the **Flow** and **Nodes** buttons of the Schematic's toolbar.
Changing a default here never changes a page you already have. Mesh Stack
graphs flow left to right for now. The Schematic's toolbar has a
**Preferences…** button that opens this page.

## Forget the tools' settings

Tools remember the settings you last used, across restarts (see [Tools
remember their settings](tool-properties.md#tools-remember-their-settings)).
**Preferences > Defaults > Tool Settings > Reset All Tool Settings** makes
every tool forget them and start from its starting values again. The
button is grey while no tool remembers anything. To reset only the tool
you have picked, press **Control+D**.

## Icon packs

The built-in Gold & Ice icons use the same charcoal edges on light and dark
panels. Some tools have a violet version for their Mesh Stack operation.
Operandi chooses the artwork for the size of the control and your display.

An icon pack swaps Operandi's icons for pictures of your own. You can
replace every icon or just a few. Any icon the pack doesn't include
stays built-in.

1. On **Defaults > UI**, press **New Pack from Built-in Icons**. Operandi
   copies every built-in icon into a new pack called **My Icons** and
   switches to it.
2. Press **Open Icon Packs Folder** and open the **My Icons** folder.
3. Edit or replace the pictures you want to change. Delete any you want
   to keep built-in.
4. Press **Reload Icon Pack** to see your changes.

A pack is a folder inside the **Icon Packs** folder. Each picture is an
SVG or a PNG file, named after the icon it replaces (for example
`eye.svg` or `auto-key.png`). If a folder has both an SVG and a PNG for
the same icon, the SVG is used. SVGs stay sharp at any size. PNGs are
scaled to fit, so 128 × 128 pixels or bigger looks best. A picture that
isn't square is fitted inside the square, not stretched.

Use **Icon Pack** to switch between packs, or choose **Built-in** to go
back to the standard icons. If a picture can't be read, its built-in
icon is shown in its place. If you delete or rename the pack you are
using, Operandi goes back to the built-in icons the next time it starts.
Each icon has one picture in a pack, whichever colour scheme you use.
Small one-colour icons, such as the arrows in lists, take on the
interface's text colour, so draw those in white.

## Common tasks

- **Change a setting**: pick a page on the left and change the row. It
  applies at once.
- **Put a page back**: **Reset Panel** at the bottom resets the current
  page; **System > Reset Preferences…** (**Edit** on a Mac) resets all of
  them.
- **Close**: **Close**, or **Esc**.

The dot before a row marks a setting saved with your preferences.

## Related

- [Keyboard shortcuts](../reference/keyboard-shortcuts.md)
- [Getting started](../getting-started.md): navigation presets
