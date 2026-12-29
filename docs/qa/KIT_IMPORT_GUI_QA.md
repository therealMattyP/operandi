# Kit import options, progress and part picking — GUI check (about 5 minutes)

QA build from branch `kit-import-progress`, with the STEP kit
(https://github.com/operandi3d/operandi-kit-step, packed with its
`package.sh`) installed and on.
Use a STEP assembly of your own with a few sub-assemblies and some
repeated parts.

1. File > Import, choose the STEP file. The **Import STEP files** dialog
   opens with Content, Tolerance, Angle, SubD, Instances and Repeat
   Tolerance; hover each one for its tooltip. Esc cancels: status "…
   canceled; nothing changed".
2. With a kit that uses Content to control part picking, choose Geometry
   and press Return. The file imports directly as one undo step. Undo,
   open the file for import again, choose the structure option and press
   Return. The progress window shows "Reading the parts of …".
3. The **Import Structure** panel comes to the front in the right column:
   the file name and the chosen options in the top row, "N of N parts"
   at its right; Import on the left of the second row, then Cancel, None,
   All and F. Rows: assemblies with the group icon, parts with the mesh
   icon, repeated parts in italic, × and Faces columns on the right.
4. Uncheck a part: its name dims and its assembly's box shows a dash; the
   count goes down. Click the assembly's box: everything in it checks;
   click again: everything in it unchecks. Drag down the boxes: every row
   passed takes the same state. Shift+click a disclosure triangle opens
   the whole subtree.
5. F, type part of a name: matches show with their assemblies; turn F off,
   the full tree and the checks come back.
6. None: Import greys out, its tooltip says "No parts are chosen". All.
7. Uncheck a sub-assembly, Import. The progress window shows "Importing
   …" with Meshing stages; Cancel (or Esc) stops it at once and the scene
   stays as it was. Again without cancelling: only the checked parts come
   in, the unchecked sub-assembly's group is missing, and one Undo takes
   the whole import back.
8. Close the panel by its tab menu, then import again: it comes back.
   Cancel in the panel: status "Import … canceled; nothing changed".
