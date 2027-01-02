<!-- help-ids: operandi.layout.zone ; template: concept ; since: 0.1.1 -->
# Viewport zones and the Windows pie

Around the views are three **viewport zones**: the **Left Viewport**, the **Right Viewport** and the **Lower Viewport**. Each one opens and closes on its own and shows what you choose for it, such as the live Preview, the Mesh Stack or the Schematic. When a zone closes, the views get back exactly the room they had.

You can open or close a zone while working in a maximised view. The main view stays maximised, and you can restore the quad view with the zone still open. This works whatever the zone shows, a **3D View** or **UV View** included. Collapsing a side column or the bottom panel row doesn't hide a zone either: zones only open and close on their own.

## Open and close a zone

1. Point at a view.
2. Hold **Alt+Space** (**Option+Space** on a Mac). The **Windows** pie opens around the pointer.
3. Move left for the **Left Viewport**, right for the **Right Viewport**, or down for the **Lower Viewport**, and let go of the keys.

A zone's button is lit while the zone is open. Pick it again to close the zone. You can also double-click the divider facing the views. Closing a side zone keeps the opposite zone at its current width. Drag the divider to resize the zone.

You can also use the three small buttons at the right end of the top bar, one each for the **Left**, **Lower** and **Right Viewport**. Each shows a window with that side filled in. Click one to open its zone, and click it again to close it. A button is lit while its zone is open. The buttons stay in the top bar even when every zone is hidden, so one click brings a zone back.

Each button has a shortcut on the number pad: **Cmd+4** for the Left Viewport, **Cmd+2** for the Lower Viewport and **Cmd+6** for the Right Viewport (**Ctrl** on Windows and Linux). Only the number pad keys work; the number keys above the letters keep their own jobs. On Windows and Linux, Num Lock must be on.

Hover over a zone button to see its name and its shortcuts, including any you mapped to it yourself. To change the keys, look for the zone lines (operandi.layout.zone) in System > Input Map. Press **F1**, then click a zone button to see what it does.

| Zone | Where | Shows at first |
| --- | --- | --- |
| **Left Viewport** | Left of the views, about two fifths of their width, as tall as the views. | **Preview** |
| **Right Viewport** | Right of everything, about a fifth of the width, the full height. | **Mesh Stack** |
| **Lower Viewport** | Under the Left Viewport and the views, about a third of the height. | **Schematic** |

## Choose what a zone shows

Each open zone has a row of icons along its top. Click an icon to show that in the zone; the one it shows is lit. Hover an icon to see its name:

**3D View**, **UV View**, **Preview**, **Render**, **Mesh Stack**, **Schematic** (which also shows materials as nodes), **Shader Tree**, **Items**, **Images** and **Preset Browser**.

The **Preset Browser** opens in a zone with its folders as big tiles, since a zone has more room than a side column. Click **Folder Tiles** in its footer to get the folder tree back. The zone and the side column each remember their own choice.

A zone can show any other panel too, such as **Properties**, **Channels**, **Groups** or **Command History**. Click the small **▾** at the right end of the zone's icon row and pick one from **All Panels**, sorted the same way as the **+** menu of a panel group. While the zone shows a panel that has no icon in the row, its name is written next to the **▾**. The quick show-and-hide still works as before, and the icons bring a usual panel back with one click.

A kit's own views, such as a renderer's picture or its compositor, are offered too while the kit is on. Each has a button with its name after the icons, and a row in the **▾** list, where they are also under **All Panels > Utilities**. If the zone is too narrow for a button, pick the view from the **▾** list. If you turn the kit off, the zone keeps its place and says so until the kit is back.

You can also choose from outside the zone, even while it is closed. At the right end of the mode bar, right-click a zone button or hold down the mouse button until the list opens. The list shows the usual panels with their icons first, then the views of your kits, then **All Panels**. Pick one and the zone opens with it. The small triangle in the button's corner marks that it has this list.

The **Lower Viewport** also offers **Timeline** with a clock icon. It shares
playback and the current frame with the full-width Timeline, which you can
still show or hide from the bottom bar.

Each thing shows in one zone at a time: pick it for another zone and it moves there. A panel that was a tab in a side column leaves the column while a zone shows it, and goes back to its tab afterwards.

While a zone is open, the views have the same row of icons. There, a click changes what the view itself shows, in the same place.

## Show any panel in a view

A view can show any panel, not only a 3D or UV view:

1. Click the small **▾** at the right end of the view's header.
2. Pick a view or a kit's view at the top of the list, or a panel from **All Panels**.

To see a panel beside your 3D view, split the view first: right-click the dot at the view's top left, choose **Split Horizontal**, **Split Vertical** or **Split Quad**, and then pick the panel in one of the parts.

While a view's place shows a panel, the row of icons stays along its top, so one click on **3D View** brings the view back. The **▾** is at the row's right end. The viewport zones open and close around it as before, and the layout keeps it.

A panel shows in one place at a time. A tab of a side column goes back to its column when the view shows something else. The **Timeline** opens in the **Lower Viewport** only, and a view in its own window can't show a panel.

Every layout keeps its own zones: which are open and what each one shows. Switch to another layout and back, or quit and start again, and they come back as you left them. A copy you make with **Layout > Save Layout As…** starts with the same zones, and a layout you rename keeps its zones.

## Preview and Render in a zone

**Preview** in a zone is the live render, with its own toolbar, the same as in its own window. Showing it starts the Preview; when no zone shows it any more, it stops. **Render** shows the render window's picture and controls. While a zone shows one of them, its own window stays closed.

## Switch layouts

The other five buttons of the pie are your first layouts, as in the **Layouts** pie, with the open one marked. Pick one to switch to it.

The tool you have on stays on when you switch, and you go on with the same shape. A half-drawn **Pen** polygon goes on where you left it.

In the **Animate** layout, **Alt+Space** opens the **Animate** pie instead. Pick **Layouts** in it, then the layout you want.

## Tap instead of hold

Tap **Alt+Space** without moving and the pie stays open. Click a button to run it, or press Esc or click elsewhere to close the pie and change nothing.

## Use another key

The pie is **Pie: Windows** in System > Input Map. Give it any key there, the same way as any other shortcut.
