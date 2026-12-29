# Center and Pivot GUI checks (#844)

- UIC-22..24, UIC-04/06. Pick Center and Pivot on the mode bar and from Select. Check the selected state and help topic. In a narrow window, use the mode bar overflow.
- UIC-76, UIC-161. On a rotated mesh with a child, drag a Center marker using Move and Rotate. Check that the mesh and child stay in place. Cancel a second drag, then undo and redo the first.
- CP-30/31. Offset and turn a pivot. Check the line back to the center. Switch to Items and rotate around the new pivot.
- UIC-10, UIC-80..99. Try both Bounding Box menus and Setup's Position and Rotation dialogs. Check Local, World, Enter and Esc. Select a second item and match its frame. Set a frame to a tilted Work Plane.
- UIC-160/164/225. Replay a Bounding Box or Setup command from Command History. Each mode change and each frame edit is one undo step.
- CP-51. Save, close and reopen the scene. Export the test mesh to LXO, reopen it in Operandi and check both markers.
