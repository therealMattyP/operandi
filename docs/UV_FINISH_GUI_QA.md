# UV tools finish: GUI check

Branch `claude/project-thread-ll5iqr`. Specs:
`specifications/uv-editing-2026-11-16`, `specifications/uv-2026-11-16`.
Use the QA app from `~/Developer/Operandi-Builds` with its own data
folder. Claude can't click in Operandi, so this pass is for Jason or Codex.

Set-up: Create a Box (Segments 2), switch to the UV layout (UV tab in the
layout bar).

1. **Project.** UV tab > Project. The box gets Planar UVs at once. With
   Axis Y, U increases along +X and V along +Z. Check that UV Map starts
   at Texture with Create New Map and World Space on. Project a 2 × 1
   ground quad with Planar Y and Settings Automatic. Both axes fill the
   tile. Rotate its item about Y and toggle World Space to compare the
   world and item directions. On a one-segment cube, Cubic gives six
   squares on top of each other. With Barycentric, a quad hits the tile
   corners and a 3:1 right triangle keeps its proportions.
   Cylindrical, Axis Y: one band round the box, with the seam on the −Z
   side. Repeat on a one-segment cube and check that the −Z face extends
   below U = 0.
   Settings Manual greys nothing but Seam Angle (not Cylindrical) and moves
   the projection with Size and Center. Space drops it; Cmd+Z undoes it.
2. **Project from View.** Front view, select the front face, UV tab >
   From View, click in the 3D view: the face's UVs look like the face does
   from the front. Orbit and click again: they change.
3. **Unwrap tool.** Select the box's top rim and one vertical edge (Edge
   mode), UV tab > Unwrap: the cross layout shows at once. Drag left and
   right in either view: Iterations follows and the layout re-solves.
4. **Relax.** UV tab > Relax, Mode Spring, drag right: the islands smooth
   out. Boundary Locked: borders stay put. A Linear falloff limits it.
5. **Unwrap & Relax.** One click runs both; turning off Relax gives the
   plain unwrap.
6. **Element Move click.** UV view, W then Element Move (Deform tab), click
   a UV point without dragging: a teal U arrow and yellow V arrow appear on
   it. Drag the teal arrow: the point slides in U only.
7. **Soft Drag in UV.** Deform tab > Soft Drag, press and drag in the UV
   view: what's inside the circle moves, fading to its edge. Right-drag
   sizes the circle.
8. **Jitter on UVs.** Deform tab > Jitter in the UV view: Range Z and
   Enable Z are greyed; dragging right scatters the UVs; the box doesn't
   move.
9. **Slide's UV Map.** Edge mode, select an edge loop, Slide, set UV Map to
   Texture in Tool Properties: dragging slides the UVs, not the points.
10. **Align and Pack.** With two islands: U Min lines up their left sides;
    Orient Pieces squares a turned island; To Origin moves it to 0,0;
    Texel Density... Apply Individually 512 resizes each island.
    Select one island, choose Texel Density... > Sample, then select the
    other island and reopen the dialog. Individually uses the sampled
    density, and Undo restores the resized island.
    Try the same using `operandi.uv.sampleTexel` then `operandi.uv.texel`.
11. **Split and Sew.** Select a shared UV edge, Shift+Split: the islands
    come apart. Select it again, Sew: they join halfway. On a far
    island, click its seam edge and Shift+Move and Sew: it stays and the
    other island comes to it. Alt keeps the other one instead, and a plain
    click brings both halfway.
    For UVT-343, click each side of a split edge in turn, then repeat on
    one of its endpoints in Vertex mode. The clicked copy takes the
    selection colour and its partner brightens. Join the seam and check
    that a click shows only the selection colour.
12. **Utilities.** Border selects every island outline; Select Error
    UVs... with only Flipped ticked adds a mirrored island to the selection
    and says how many it found; UV Map lists every selected mesh's maps;
    opened again it offers the same map and ticks, but not after Cancel;
    Delete then Unmapped selects that polygon; Copy, select another polygon, Paste puts the UVs there;
    Rotate turns a quad's texture 90°.
    Ctrl-click Sew, change Connect To, OK, Ctrl-click again: it's still
    there. Change it and Cancel: the last OK'd choice comes back.
13. **Sub-D speed.** A Sub-D sphere (Level 3) in the UV layout with the
    3D view's Checker on: Move in the UV view stays smooth.
14. **Cut Map.** Select the box's top ring of edges, Cut Map > Add Seam:
    Show UV Seam (3D view's Display) draws them pale lavender. Clear the
    selection, Unwrap Tool (in Cut Map): it cuts there. Seam Marker with
    one edge of a ring selected marks the whole ring.
15. **UV Symmetry.** UV view header Sym: U. Move one UV point on the left
    of 0.5: its partner on the right moves mirrored; the dashed line shows
    at 0.5. Center welds UVs sitting on the line.
16. **Symmetrize.** A symmetric mesh with a wrecked -X half: Symmetrize...
    (X, Positive to Negative, U) copies the +X half's UVs back mirrored.
17. **Overlays.** Flipped tints a mirrored island yellow; Coverage shows
    lower right and updates when a drag ends; zooming out shows 1002,
    1011... in their tiles.
18. **Pack regions.** Pack UVs... with Nearest, Polygon Tag (Material),
    By Item, Background Constraint and Pack UVs to New Map each do what
    their tips say.
19. **Atlas.** Project > Projection Type Atlas on a sphere: many small
    charts fill the tile. Atlas 2 with Segments 4: fewer, larger charts;
    Segments and Iterations change them live.
20. **Peeler.** A tube (Edge mode), select one vertical line of edges, UV
    tab > Peeler: an even strip; Uniformity 0 % follows the 3D spacing.
21. **Export and convert.** Texture > Export UVs to SVG...: the file opens
    in a browser as the layout. Convert UVs to Mesh makes a flat "<name>
    UVs" item. Transfer UVs with two identical meshes selected (source
    first) copies the UVs.
22. **Box Transform.** UV tab > Box Transform with an island selected: a
    yellow box round it. Drag inside to move (Shift snaps its corner to the
    grid), drag the blue circle to turn (Ctrl steps 15°), drag the cross to
    move the pivot, right-drag a side to stretch from the opposite side.
23. **Split and Sew brush.** UV tab > Brush, brush over a shared UV point:
    it splits. Shift-brush over it again: it joins. Right-drag sizes the
    brush; click Brush again to stop.
24. **Relax pins.** Relax, Interactive on, Iterations 10: click two UV
    points (blue squares), drag one: the island stretches between them.
    Ctrl-click removes a pin.
25. **Icons.** The UV tab and the Edit tab's UV group show the new icons.
26. **UV tab layout (UVT-300–302, UVT-A44).** At 1440 × 900 and default
    panel width, find **Project**, **Unwrap**, and **Relax | Rectangle |
    Peeler** without scrolling. Collapse **Create**, check that **Tools**
    is still visible, and reopen **Create**. Open **Cut Map…** to find the
    seam controls. Check that the one-shot unwrap dialogs are on **Edit**.
