# Falloffs batch 1: GUI check

Build: `Operandi falloff-panel <commit>.app` in `~/Developer/Operandi-Builds`.

1. Select some polygons, press R (Scale), then Falloff ▸ Selection. Tool
   Properties shows Scale's rows, then a "Selection Falloff" section: Steps,
   Shape, In, Out, Mix Mode. In and Out are greyed; hover says "Only used
   when Shape is Custom".
2. Set Shape to Custom: In and Out light up and edit the ramp live.
3. Change Steps in the panel; the scale re-applies. Right-click in the view:
   Steps goes up by one. Right-drag right/left: Steps goes up/down.
4. Falloff ▸ Add ▸ Linear: a second "Linear Falloff" section appears with
   Start, End, Symmetric, Shape, In, Out, Mix Mode, Auto Size X/Y/Z,
   Reverse and Remove. Remove takes it off.
5. Change the first section's Mix Mode: nothing moves (no effect on the
   first layer).
6. Drop the tool (no edit in progress), press Esc over the view: the falloff
   is cleared and its sections go.
7. With no tool open, Falloff ▸ Radial: its section still shows in Tool
   Properties.
8. View ▸ Show Falloffs off: the coloured weight dots go; on brings them back.
9. Falloff menu: no option rows; (none), the five types, Add ▸, Clear Falloffs,
   Weight Map.
10. Select one side of a moved cube in Polygon mode. Choose Radial, then
    Auto Size. The center sits on the selected side. Drag off the handles
    in the view; the falloff keeps its fit. Draw in View lets you draw it again.
11. Choose a Linear falloff and draw it across the view. In **Symmetric**,
    choose **Start**. The outline widens again past **End**. Choose **End**.
    A second tip appears past **Start**. Drag either original handle and
    the mirrored outline follows. Choose **None** to return to one wedge.
12. Choose **Shape → Curve** on a Linear falloff. With Move previewing, click
    the curve to add a key and drag it. Check the mesh while dragging, then Undo
    and Redo once. Right-click the inside key to remove it. Check that the
    endpoint keys move only vertically.
13. Repeat on a Mesh Stack falloff linked to Push. Save and reopen both scenes
    and check the keys. In the command field try
    `operandi.falloff.setCurve keys:{[[0,1],[0.5,0.8],[1,0]]}`.
