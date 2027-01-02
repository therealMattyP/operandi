<!-- help-ids: Spiral, operandi.spiral, curve.spiral.item, Helix, Spring ; template: tool ; since: 0.1.2 -->
# Spiral

**Spiral** draws a coil between the points you click: a spring, a phone
cord, a screw thread or a flat watch spring. Each point has its own radius
and its own number of turns, and the spiral stays adjustable afterwards as a
step in the [Mesh Stack](../panels/mesh-stack-tool-steps.md).

## How to use

1. Hold down **Curve** in the **Draw** section of the **Main** tool tab, then
   pick **Spiral**. It's also in the **Curve** tab.
2. In the **3D view**, click where the spiral starts, then where it ends. It
   starts with 12 turns.
3. Shape it:

   - Click again to add a point after the current one. At the end of the
     spiral the coils go on as tightly wound as they were.
   - Drag a point's red square to move it; **Control**+drag keeps it on one
     axis. The line through the points stays smooth.
   - Drag a ring's green square to change its radius.
   - Drag around the first ring to turn where the coil starts.
   - Middle-click a point to delete it. **Shift**+middle-click also deletes
     every point after it.
   - **Shift**-click in empty space to start another spiral.
   - Drag away from the handles to change numbers: see
     [Mouse drags](#mouse-drags).
4. Press **Q**, or click **Drop**, to close the tool.

While the tool is on, **Undo** takes back one click or drag at a time. Once
you close it, the whole spiral is one undo.

To add a point without changing the curve, set **Mode** to **Insert** and
click on the line through the middle of the coil. The turns are shared
between the two sides.

If no mesh is selected, the tool makes a new one.

## Properties

Click a point to see its own values.

| Name | What it does | Default |
|---|---|---|
| **Mode** | What a click does: **Add** points, **Insert** one on the center line, **Edit** them, or **Delete** them. | Add |
| **Number of Points** | How many points there are. More go into the longest stretches without changing the curve; fewer takes the last ones away. | the points you clicked |
| **Current Point** | Which point the next values belong to. | the last one |
| **Position** | The point's place (X, Y, Z). | where you clicked |
| **Radius** | How wide the coil is at the point. It blends to the next point's. 0 draws the coil to a point. | a quarter of the distance between your first two clicks |
| **Wind By** | For the whole spiral. **Turns**: you say how many coils each stretch has. **Spacing**: you type the exact distance from one coil to the next, and the **Turns** row becomes a **Spacing** row. See [Exact spacing](#exact-spacing). | Turns |
| **Turns** | How many times it goes around from this point to the next one. Parts of a turn are fine. Greyed on the last point. | 12 |
| **Spacing** | With **Wind By** on **Spacing**: the distance from one coil to the next, along the center line, up to the next point. Greyed on the last point. | the spacing it had |
| **Bias** | Above 0 % the turns gather near this point; below 0 % they keep away from it. The number of turns stays the same. | 0 % |
| **Easing** | How gradually the radius and the spacing of the coils change at each point. At 0 % they change at once. | 100 % |
| **Direction** | **Counterclockwise** or **Clockwise**, looking back from the end of the spiral to its start. | Counterclockwise |
| **Start Angle** | Where around the first point the coil starts. | 0° |
| **Flat** | Lays the coil flat at the first point, like a watch spring. If every **Radius** is the same, the first one becomes 0; turning **Flat** off gives it back. | Off |
| **Points per Turn** | How many points the finished curve has each time around. | 12 |

## Mouse drags

Once there is a spiral, a drag anywhere off its handles changes the current
point's numbers. More is right or up.

| Drag | Sideways | Up and down |
|---|---|---|
| Right button, tool on | **Turns**, or **Spacing** when **Wind By** is on it | **Bias** |
| Middle button, tool on | **Current Point** | **Radius** |
| Left button, on the Mesh Stack step | **Radius** | nothing |
| Middle button, on the Mesh Stack step | **Current Ring** | **Start Angle** |
| Right button, on the Mesh Stack step | **Turns** or **Spacing** | **Bias** |

On the last point, **Turns** and **Spacing** are the ones of the stretch that
leads to it, so you can drag right after your first two clicks. To change what
a drag does, use the mouse icon at the left of a number; see
[Hauling](../interface/hauling.md).

## Exact spacing

For a screw thread, or anything that has to fit:

1. Set **Wind By** to **Spacing**. Each stretch keeps the average spacing it
   had.
2. Type the **Spacing**, the **Radius** of each point and their
   **Position**s.
3. Set **Points per Turn** to 24 or more. The curve's points are always
   exactly on the radius and spacing you typed. Between them it strays by up
   to about 0.4 % of the radius at 12 points per turn, and 0.03 % at 24.

The coils are then even, and the radius changes in a straight line from
point to point, as on a tapered thread. **Easing** and **Bias** do nothing,
so they are greyed. When you move a point the spacing stays and the number of
turns changes; the status line shows it.

## Change it later

The spiral is a **Spiral** step in the mesh's Mesh Stack. Pick the step and
the handles come back; double-click the line through the middle to add a
point. Turn the Spiral tool on with the step picked to go on drawing it.
Every value can be keyed or driven, and a key stays with its point.

- For a solid wire, add **Strand Tubes** above the step and raise its
  **Width**: it starts at 1 mm, which is hard to see on a big spring.
- For a screw thread or a bent rail, draw the profile in another mesh and add
  **Curve Extrude** there, with the spiral's mesh as its **Path Item**. It
  follows every later change to the spiral. **Curve Clone** places copies
  along it the same way.
- For an ordinary curve you can edit point by point, freeze the stack.

Whatever runs along a spiral keeps the same side outward, so a thread's
profile doesn't roll over on its way up. The spiral keeps this in a weight map
named **outward**, which stays with the curve when you freeze it; clear that
map to have the curve followed like any other.

You can also add the step yourself: **Add Operator > Create > Curves >
Spiral** starts with an upright spring at the mesh's origin.

## Tips

- For a cone, give the two ends different radii. For a tapered tip, set the
  last radius to 0.
- Where the line bends more tightly than the coil is wide, the coils run
  into each other. Tool Properties says so; make the radius smaller there or
  the bend wider.
- To change the coil halfway, add a point there and set its **Turns** and
  **Radius**.

## Related

- [Curve](curve.md), [Bezier](bezier.md), [B-Spline](b-spline.md)
- [Mesh Stack](../panels/mesh-stack-tool-steps.md)
