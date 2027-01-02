<!-- help-ids: Interface, 3D View, operandi.help.whatsThis ; template: panel ; since: 0.1.0 -->
# Interface

Tools are on the left, your scene is in the middle, and lists and settings are on
the right. The bar along the top sets what you select and how tools behave.

![The Operandi window with numbered parts](../images/window.png)

*The work plane's grid (15) is switched on for this picture.*

## Parts of the window

| | Part | What it's for |
| --- | --- | --- |
| 1 | **Zone buttons** | Open and close the areas [around the views](windows-pie.md) |
| 2 | **Tool sets** | Switch to the tools for modeling, UVs, painting, rigging, animation or games |
| 3 | **Tool Tabs** | Pick which tools the Toolbox shows. See [The tool bar](tool-bar.md) |
| 4 | **Panel tabs** | Switch between the panels in one place. **+** adds a panel |
| 5 | **Transform tools** | **Transform**, **Move**, **Rotate** and **Scale** |
| 6 | **View dot** | Drag to move the view. Right-click for its menu |
| 7 | **View header** | Choose the camera, the look and what the view shows |
| 8 | **Navigation buttons** | Drag to pan, turn or zoom. The gear opens the view's settings |
| 9 | **Toolbox** | Click a tool to start it |
| 10 | [**Items list**](../panels/items-list.md) | Everything in your scene. The eye hides an item |
| 11 | **3D view** | Where you see and shape your model |
| 12 | [**Properties**](../panels/properties.md) | Settings of the selected item |
| 13 | [**Tool Properties**](../panels/tool-properties.md) | Settings of the tool you are using |
| 14 | **Grid** | The ground. In flat views it faces you |
| 15 | [**Work Plane**](work-plane.md) | The grid that new shapes land on |
| 16 | **Axis marker** | Which way X, Y and Z point, and the work plane in use |
| 17 | **Readout** | What is selected, and the size of one grid square |
| 18 | **Command** | Type a command and press **Return** |
| 19 | **Message line** | What just happened |
| 20 | **Mode bar** | Holds parts 1, 2 and 21 to 23 |
| 21 | [**Selection modes**](../selection/selection-modes.md) | What a click selects: points, edges, polygons or items |
| 22 | **Modeling aids** | How tools behave. See below |
| 23 | **Render** and **Preview** | Make a picture of your scene, or see one while you work |

Between the message line and **Command** is the **center bar**. While a tool is
on, it says how to use it. Point at one of the tool's handles and a short name
shows beside it, while the center bar says what dragging it does, what **Ctrl**
adds and how to leave the tool. If the bar is too narrow, point at it to read
the rest.

On Windows and Linux the menus are in a row at the top of the window. On a Mac they
are at the top of the screen.

## Modeling aids

| Button | What it does |
| --- | --- |
| [**Action Center**](action-centers.md) | Where tools turn and scale from |
| [**Falloff**](falloffs.md) | Makes a tool fade out across the selection |
| [**Symmetry**](symmetry.md) | Repeats your edits on the other side |
| **Mesh Constraint** | Keeps what you move on the surface of the other visible meshes |
| [**Snapping**](snapping.md) | Makes points jump to the grid or to other geometry |
| [**Work Plane**](work-plane.md) | Lays the work plane on what you selected |
| **Drop Action** | What happens when you drag one item onto another in the view, such as **Parent** or **Match Position** |

A lit button is on. Right-click **Symmetry** or **Mesh Constraint** for its options.

**Drop Action** works in **Items** mode with no tool active.

## Look through a camera

1. Click **Perspective** in the view header.
2. Open **Camera** and pick one. **(Render Camera)** is the one that renders.

**Light** in the same menu looks through a light.

## Move the Mode bar

Right-click an empty part of the bar and choose **Dock at Top** or **Dock at
Bottom**. Buttons that don't fit are under **»** at its end.

## Get help on anything

1. Press **F1**. The pointer becomes a question mark.
2. Click a button, a menu entry, a panel or the view. A small card says what it
   is and, if it can't run now, why.

The card's buttons go further:

- **Start Lesson** teaches it in a practice scene, if there is a
  [lesson](tips.md#lessons) on it.
- **Show Me Where** points at its button, after you picked it in a menu.
- **Open Guide Page** opens its page in your browser.

A click elsewhere or any key closes the card. Press **Esc** to stop before you
have clicked anything.

## Keys

| Key | What it does |
| --- | --- |
| **Y**, **W**, **E**, **R** | Transform, Move, Rotate, Scale |
| **1**, **2**, **3**, **5** | Points, edges, polygons, items |
| **N** | Add an empty mesh |
| **O** | Open the settings of the view under the pointer |
| **F9**, **F8** | Render, Preview |
| **Shift+F9** | Render only the selected items |
| **Control+Tab**, **Control+Shift+Tab** | Next or previous Tool Tab |
| **Option+Tab** (Mac), **Control+Page Down** (Windows, Linux) | Next tool set |
| **Option+Shift+Tab** (Mac), **Control+Page Up** (Windows, Linux) | Previous tool set |

## Related

- [Getting started](../getting-started.md)
- [Panels and docking](panels.md)
- [Big scenes](big-scenes.md)
