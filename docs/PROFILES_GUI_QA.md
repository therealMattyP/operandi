# Profiles, Slice 1: GUI check (branch profile-library)

On a QA build. Tick each line.

1. Cube, Polygon mode, select the top, Bevel (B). Profile menu lists None, then Linear … Saw Notch (16). Pick **Round**: the walls round off. Pick **Smooth**, Segments 5: refused with the 1/2/3/4/8 message. **Round**, Segments 5: five rings.
2. Content Browse: Profiles shows Basic, Grooves, My Profiles. Basic shows 11 thumbnails, Grooves 5. Click **Ogee**: the Profile row says Ogee. Ctrl-click (Cmd on a Mac) Ogee: back to None.
3. Edge mode, select one cube edge, Edge Bevel, Inset 0.2. Profile **Round**, Segments 1: 8 rows on a round. Edge Shape is greyed with a reason. **Reverse Depth** makes it a cove. **Step**, Segments 4: a stair. Depth 0: flat. Profile None: back to Edge Shape.
4. Loop Slice on a ring: the Profile list holds all 16; a groove cuts as before.
5. New mesh item, Front view, Pen tool: draw an open zig-zag left to right. Items list, right-click the item > Presets > **Save Profile Preset…**: Axis Z, Dimension 1D. OK. Bevel's Profile menu and Content Browse > My Profiles > Profiles show it at once, with its thumbnail; bevel a cube with it.
6. Save again with the same name: refused, the dialog stays open. Drag the item onto a subfolder in the Preset Browser: the drop menu has **Save Profile Preset…** and it saves there. Open the saved folder under My Profiles, switch between List and Thumbnails, then use Parent, Back and Forward. Check the tool's picked profile stays the same while navigating.
7. Draw a closed curve, save it: Dimension starts at 2D, and it does not appear in the 1D pickers.
8. Undo / redo after a profiled Bevel and Edge Bevel: geometry comes and goes cleanly.
