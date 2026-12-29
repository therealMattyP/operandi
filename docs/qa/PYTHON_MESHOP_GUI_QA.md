# Python Mesh Op: GUI check (branch python-meshop)

Use a QA build made with Python (`scripts/bundle-dev.sh` with
`development/python`, or `OPERANDI_PYTHON_BUILD=system`) and its own data
folder. Model layout.

1. New scene, add a Cube. In the **Mesh Stack**, **Add Operator ▸ Mesh
   Operations ▸ Python ▸ Python Mesh Op**. The row appears; **Properties**
   shows **Script** (Approval "No script yet", Load Preset, an empty
   editor) and **Channels** ("No channels").
2. **Load Preset ▸ Pyramid**. The editor fills; nothing changes in the
   view yet. **Apply Script**: the cube becomes a pyramid, Approval reads
   "Approved on this computer", Channels shows Base Width, Height, Sides.
3. Drag **Sides** from 4 to 8: the pyramid follows live; Ctrl+Z once
   takes the whole drag back.
4. In the editor, change `channels["height"]` to `channels["heigth"]` and
   **Apply Script**: the row turns red; Properties shows the error with
   line number and the missing-channel message; the cube shows.
   **Revert Script** does nothing now (no unapplied edits); fix the typo
   and Apply again.
5. Add `print(len(mesh.points))` inside `run` and Apply: "8" shows under
   the editor.
6. Save the scene, File ▸ New, open it again: the pyramid is back,
   approved. Quit, reopen the app and the scene: still approved.
7. Delete `python_meshop.key` from the QA data folder, restart, open the
   scene: the row is red, "Not approved…"; **Approve** makes it run.
8. Type `import os` at the top and Apply: refused with the sandbox
   message, the cube passes through.
9. Load **Wave** on a subdivided plane (Segments 20) and play the
   timeline: the surface waves.
10. Window ▸ MCP Bridge on; from an agent: `pymeshop_set_code` with
    preset Fish Scales on the active mesh, then `viewport_capture`.
11. Select two polygons of a cube in Edit Base Mesh, add a Python Mesh Op
    at the bottom: its Selection shows them. Load **Matrix**, Apply, set
    Move Y to 0.5: only those polygons move.
12. Add a Linear falloff under the op (Add Falloff): the move fades.
13. Draw a curve item; on a box with segments along X add an op with
    **Curve Deform**, pick the curve under **Inputs**: the box bends
    along it. **Rail Curve** with Animate on runs copies along it while
    the timeline plays.
14. **Vertex Maps** on a sphere: the Vertex Map list shows Height,
    Normal Color, Inflate and Top View; Normal Color shows in Vertex Map
    shading.
15. **Gradient Channel** on a 2 m sphere: **Properties** shows a **Lift**
    curve strip with two keys and a key list. Drag the right key up: the
    sphere's far points rise as you drag; release is one undo step.
    Change a key's shape to Stepped: the result jumps.
16. **Icosahedron**: with **Info** on, three crossing rectangles and the
    edge lines; Info off: a closed icosahedron, shading facing out.
17. **Detriangulate** on a triangulated plane (Triangulate it first, then
    add the op): quads again. **Spin Edge** with the op's Selection
    picking two neighbouring quads: the edge between them turns; Spin 2
    turns it further.
18. Add Particles (Physics), play to frame 30, link the Particles item
    under the op's **Inputs** on an empty mesh, preset **Plexus**: lines
    between nearby particles follow them as the timeline plays.
    **Particle to Vert**, then a Replicator on that mesh: copies sit on
    the particles, turned like them.
19. **Recaman's Sequence** on an empty mesh: arcs along X. **ReOrient
    Mesh** on an imported tilted part: pick three point numbers; the
    part lies flat.

### Script editor

1. Load **Pyramid**: the editor shows line numbers on the left and
   coloured keywords, strings, numbers and comments; long lines wrap
   with one number per line.
2. Change `return out` to `return out.points[999]` and Apply Script: the
   failing line and its number turn red; **Log** shows the error with
   "at line N". Edit any character: the mark goes away; Revert Script:
   it comes back.
3. In the Log, **Go to Line**: the cursor sits at the start of that
   line, the editor focused. Type a character to check.
4. Add `print("hi")` at the top of `run`, apply, and play the timeline
   with a script that reads `scene_time`: the log shows one entry with
   "and the next N" growing, not one per frame.
5. **Clear Log**: the log empties; the next run is numbered on from the
   last. Undo after Clear Log undoes the last real edit, not the clear.
6. Light scheme (Preferences > Display): the colours stay readable.
