<!-- help-ids: Work Plane, Work Plane Settings, operandi.workPlane.alignToScreen, operandi.workPlane.tool, operandi.workPlane.addBookmark, operandi.workPlane.useBookmark, operandi.workPlane.renameBookmark, operandi.workPlane.removeBookmark, operandi.workPlane.alignToGeometry, operandi.workPlane.alignToSelection, operandi.workPlane.alignToView, operandi.workPlane.offsetToSurface, operandi.workPlane.reset, operandi.workPlane.walk, operandi.workPlane.rotate, operandi.workPlane.offset, operandi.workPlane.edit, operandi.workPlane.matchPosition, operandi.workPlane.matchRotation, operandi.workPlane.matchItemPosition, operandi.workPlane.matchItemRotation, operandi.workPlane.matchCenterPosition, operandi.workPlane.matchCenterRotation, operandi.workPlane.matchPivotPosition, operandi.workPlane.matchPivotRotation ; template: concept ; since: 0.1.0 -->
# Work Plane

The work plane is an adaptive grid in the 3D views. New shapes and new points
land on it, and **Move**, **Rotate** and **Scale** line up with it.

It turns as you orbit: flat on the ground when you look down, upright when you
look from the side. To build on a slope or a wall, you fix it there yourself.

You see its grid once you fix it. To see it all the time, press **O** over a view
and set **Show Work Plane** to **Always**, under **Visibility**.

## Draw on a slanted polygon

1. Press **3** for **Polygons** and click the polygon.
2. Click **Work Plane** in the [Mode bar](window.md). The button lights up and a
   grid appears on the polygon.
3. Draw a [Cube](../modeling/cube.md). It sits on the slope.
4. Click **Work Plane** again to go back to normal.

In a narrow window the button is behind the **»** at the end of the bar.

## Fix it somewhere else

Select something, then click **Work Plane**:

| Select | The plane goes |
| --- | --- |
| A polygon | Flat on it |
| Several polygons | To their middle, lined up with them |
| An edge | Along it |
| Two edges that meet | To the corner they share, along the one you picked first |
| Several edges | To their middle, lined up with them |
| Three points | Through all three |
| One point | To that point, without turning |
| An item | To the item, turned the same way |
| Several items | To the one you picked first |

You can also skip the selecting. Point at a surface and press **Home**.

## Look straight at it

1. Fix the plane.
2. Switch the view to **Top**, **Front** or another flat view.

The flat views turn to line up with the plane, so you can work on a slanted part as
if it lay flat. They turn back when you reset it. **Perspective** and camera views
stay as they are.

## Turn it

1. Right-click **Work Plane** to open its settings.
2. Click **Rotate Work Plane…**.
3. Pick an **Axis**, type an **Angle** and click **OK**.

For a quarter turn, press **Shift+Page Up** or **Shift+Page Down**.

## Move it

Press **Page Up** to raise the plane by one grid square, and **Page Down** to
lower it.

For an exact distance:

1. Right-click **Work Plane** and click **Offset Work Plane…**.
2. Pick an **Axis**, type an **Offset** and click **OK**.

## Place it by hand

1. Right-click **Work Plane** and click **Work Plane Tool**.
2. Click in the view where you want the center.
3. Drag the red or blue square to tilt it. Drag the green arrow to raise or lower
   it.
4. Untick **Preview** in [Tool Properties](../panels/tool-properties.md). The
   plane moves there.
5. Press **Q** to put the tool away.

## Reset it

Press **End**, or click the lit **Work Plane** button.

## Put an item on the plane

1. Fix the plane where you want the item.
2. Press **5** for **Items** and select the item.
3. Click the bone in the Mode bar to show the **Setup** tools, and open the
   **Setup** tab.
4. Under **Set**, click **To Work Plane Position**. The item moves to
   the plane's center.
5. Click **To Work Plane Rotation** to turn it to match.

## Settings

Right-click **Work Plane**, or press **Shift+End**. Click the circle at the top
right to keep the panel open.

| Setting | What it does |
| --- | --- |
| **Reset Work Plane** | Goes back to normal. |
| **Align Work Plane to Selection** | Puts the plane on what you selected. |
| **Rotate Work Plane…** | Turns it by an angle. |
| **Offset Work Plane…** | Moves it by a distance. |
| **Edit Work Plane…** | Sets its center and rotation as numbers. |
| **Work Plane Tool** | Places it by hand. |
| **Align to Screen** | Lets you draw facing the screen while the plane isn't fixed. |
| **Draw Axes** | Shows the plane's own X, Y and Z lines. |
| **Assign Bookmark…** | Gives the selected polygons a name, so you can come back to them. |
| **Use Bookmark** | Puts the plane back on the polygons with that name. |
| **Grid and Work Plane Settings** | Opens the [grid preferences](../panels/preferences.md#grid-and-work-plane). |
| **Work Plane Opacity** | Makes the plane's grid fainter or stronger. |

## Keys

| Key | What it does |
| --- | --- |
| **Home** | Fix the plane on the surface under the pointer |
| **Shift+Home** | Fix it on the selection |
| **Control+Home** | Fix it facing the view |
| **End** | Reset |
| **Page Up**, **Page Down** | Raise or lower it one grid square |
| **Shift+Page Up**, **Shift+Page Down** | Turn it 90° |
| **Alt+O** | Fix it straight, not tilted, at the depth of the surface under the pointer |
| **Shift+End** | Open the settings |
| **Numpad \*** | Show or hide its grid |

## Related

- [Action Centers](action-centers.md)
- [Snapping](snapping.md)
- [Centers and Pivots](../modeling/center-pivot.md)
