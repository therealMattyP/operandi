<!-- help-ids: DForm, Bend++, operandi.bendBox, deform.bendBox.item ; template: tool ; since: 0.1.0 -->
# DForm

**DForm** bends, tapers, bulges and twists the selection inside a box that fits itself round it. A curve runs up the middle of the box, with a **ring** at each end; you can add more rings between them. Every part has its own handle.

DForm has taken the place of [Bend](bend.md), [Taper](taper.md), [Twist](twist.md) and [Bulge](bulge.md) on the tool tab. Those tools still work: type their name on the command line. DForm was first called Bend++, and that name still works in Find, shortcuts and scripts.

## How to use

1. Select what you want to change, or nothing to work on the whole mesh.
2. Click **DForm** in the **Rotate Tools** section of the **Deform** tool tab, or press **Control+E**. Its handles show at once.
3. Drag the handles:
   - **The ball** past the end of the box: drag it the way you want it to lean. This is **Strength**.
   - **The bottom ring's line**: drag it to turn the way it bends. This is **Direction**; the arrow in the ring shows it.
   - **The green square** on any ring: drag it out to make the mesh wider there, or in to make it narrower.
   - **The top ring's line**: drag it to twist the mesh.
   - **The line of a ring you added in between**: drag it to bend another way from there on. Half round bends back the other way and makes an S; a quarter round heads off sideways. With no bend yet you won't see a change.
   - **The red squares** on the two ends: drag them along the box to set where the bend starts and stops. Past the top one the mesh carries on straight, so for an elbow or a finger drag it down to where the bend should end.
   - **The curve**: drag it to move the whole box across the view, to change what the bend, the sizes and the twists turn round. Dragging moves it flat to the view, so check from the front and the side.
4. Click a spot on the mesh to start the bend there. The far end of the box stays where it is, and a bend you already made follows.
   Whatever is past the start, below the bottom ring, stays exactly as it was, even when you size or twist that ring. For a soft start of a size, leave the bottom ring at 100 % and size the next one. For a soft start of the bend, raise the bottom ring's **Falloff**.
5. Double-click the curve to add a ring there. Drag its red square to slide it along the curve. It carries on the way the ring below it leans until you turn it, so a new ring changes nothing by itself. To twist the mesh at a ring in between, use **Twist** in Tool Properties.
6. Or drag anywhere away from the handles: the left button bends, the middle one steps through the rings (left or right) or, up and down, sets the **Falloff** of the bottom or top one and the **Bend** of one in between, and the right one twists (left or right) or sizes (up or down) the current ring. The mouse icons beside the values in Tool Properties show this.
7. Press **Q**, or click **Drop Tool**, to keep the change and close the tool. **Cancel** takes it back.

The current ring shows its arrow and green square. Point at another ring to see and use its own; they stay up while the pointer is in or near that ring.

Hold **Ctrl** on the ball or a ring to turn in steps of **Rotation Snap Angle**, and on a green square to size in steps of 5 %. On a red square, **Ctrl** slides a ring to every 5 % of the box, and moves an end in steps of 5 % of the box's length.

The mesh is shaded where the current ring acts. With a ring on one of the ends current, that is the bend: nothing where it starts, strongest at the far end. A ring in between, or an end ring you sized or twisted, is strongest at the ring and fades out toward the rings beside it. A ring in between that you turned shows the part it steers: from a little before the ring, where the two ways blend into each other, to the next one. **View > Show Falloffs** turns this off and on, and a falloff you set shows its own shading instead. Wireframe views don't show it.

### Shapes to try

- **Taper**: drag the top ring's green square in.
- **Bulge**: double-click the middle of the curve and drag the new ring's green square out.
- **Twist**: drag the top ring's line round.
- **S-curve**: double-click the middle of the curve, drag the new ring's line half round (hold **Ctrl** for even steps), then drag the ball. The top ends up pointing the way it started, so an S takes more **Strength** than a plain bend. Turn the bottom ring to swing the whole S round.
- **A gentle curve with a tight hook**: add a ring where the hook starts and raise its **Bend**. Or set it to 0 % to keep that part straight, for a pipe with two elbows.
- **A bend that eases in and out**: the rows of the mesh stretch where a bend starts or stops all at once. Pick the bottom ring and raise its **Falloff** to start softly, and the top ring's to end softly.
- **Snake or tentacle**: add more rings and turn each one a different way.

### Only part of a mesh

Select points, edges or polygons first: the box fits round them and nothing else moves. Polygons next to the selection stretch to follow; a falloff makes that softer. To pick something else while the tool is on, hold **Q**, pick, and let go: DForm starts again on the new selection.

A bend is only as smooth as the mesh: give the bent part enough edge loops.

## Properties

| Name | What it does | Default |
|---|---|---|
| **Strength** | How far the box turns from one end to the other. | 0° |
| **Direction** | The way it bends, as a turn round the box's **Axis**. | 0° |
| **Mode** | **Limited** bends the part between the box's ends and the rest follows along straight. **Within Box** bends only what is in the box; the rest stays put. **Unlimited** bends everything. | Limited |
| **Origin** | Where the bend starts, the part that stays put: **Bottom**, **Top**, **Center C-Shape** (both ends lean the same way) or **Center S-Shape** (the ends lean opposite ways). | Bottom |
| **Axis** | The side of the box that bends. | the longest side, or **Y** when it is nearly as long |
| **Show Box** | Draws the outline of the box round the mesh. The handles show either way. | off |
| **Count** | How many rings there are. The two on the box's ends always stay. | 2 |
| **Current** | The ring the next six values belong to; 0 is the bottom one. Clicking a ring picks it too. | the top one |
| **Add Ring**, **Remove Ring** | Puts a ring in the widest gap, or takes the current one out. | |
| **Position** | Where the current ring is, from the bottom of the box (0 %) to the top (100 %). | |
| **Size** | How wide the mesh is at the current ring. | 100 % |
| **Bend** | How tightly it bends from the current ring to the next one, as a share of what **Strength** gives. 0 % keeps that part straight, 200 % bends it twice as tightly. The other parts keep their own, so the whole then turns more or less than **Strength**. The ring at the far end has none. | 100 % |
| **Turn** | How far the way it bends turns from the current ring on, counted from the ring before it. 180° bends back the other way. Only for rings between the ends. | 0° |
| **Twist** | How far the mesh turns at the current ring. | 0° |
| **Falloff** | How gradually the bend starts at the bottom ring, or stops at the top one: from next to nothing at the ring to full over this share of the box. The rest bends a little more, so it turns as far as before. Rings in between have none. | 0 % |
| **Blend** | How size and twist go from ring to ring. **Smooth** is rounded and never goes past a ring's own value; **Straight** goes in straight lines. | Smooth |
| **Size**, **Center** | The box's size and middle, under **Box**. | fitted |

The box stands straight, except round something long and thin that lies at an angle, such as an arm: there it tilts along it. With an **Action Center** that sets its own axes, the box follows those instead.

**Fit to Selection** puts the box back round the selection. The length of the bent part stays the same however far you bend it.

Size is the same in both directions across the box, so a flat plank gets thicker as well as wider.

Bend too tightly for how wide the mesh is and its inner side goes through itself. Tool Properties warns you when that may happen, and doesn't stop you.

A falloff works as with the other Deform tools: each point goes its share of the way.

## DForm in the Mesh Stack

To keep a bend you can change or animate later, add **DForm** from the **Deformers** folder of the [Mesh Stack](../panels/mesh-stack-tool-steps.md#deformer-steps) instead. The mesh itself stays as it was, and the step bends whatever comes out of the steps below it.

1. Select the mesh, click **Add Operator…** and pick **Deformers > DForm**. The box fits itself round the mesh.
2. With the step picked and no tool on, the same handles show in the view. Drag them as with the tool; double-click the curve to add a ring.
3. Away from the handles the same drags work too: the left button bends, the middle and right ones do the rings. Press **Q** to turn those off and select things again; the handles stay.

The step's values are the ones above, under **Properties**: the ring rows show the **Current Ring**. What is different:

- The box is in the mesh's own space, so the bend moves, turns and scales with the mesh.
- To bend only part of the mesh, use the step's **Influence** (a weight map, selection set, material or part) or a falloff. A click on the mesh doesn't move the start; drag the red squares.
- **Fit to Mesh** puts the box back round the mesh as the step gets it.
- Every number can hold keys. A ring's **Position**, **Size**, **Bend**, **Turn**, **Twist** and **Falloff** are keyed for that ring, and stay with it when you add or remove others.
- The view isn't shaded where a ring acts.

## Related

- [Bend](bend.md)
- [Deform tab](index.md): what the Deform tools have in common
