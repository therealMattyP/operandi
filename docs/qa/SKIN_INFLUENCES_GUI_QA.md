# Skin influences: GUI check (branch muscles-stage2-a-item-influences)

Use the QA build with its own data folder. Animate layout, Rig tab. Start
from a mesh bound to a few joints (an arm will do).

1. Add a locator beside the arm's middle. With **Setup** off, select the
   locator, then the mesh, and click **Add Influence**: the status line
   says it needs Setup mode and nothing changes.
2. Turn **Setup** on and click **Add Influence** again. In the Items
   list open the mesh and its **Skin** row: the locator is listed after
   the joints with a locator icon, not the joint icon. Click **Add
   Influence** once more: nothing new is listed and Cmd+Z undoes only the
   first add.
3. Select the locator, then the mesh. Click **Fill by Distance**: a
   dialog with **Radius** opens. Type 15 cm, **OK**. Turn on Vertex Map
   shading with the locator selected: weight is strongest by the locator
   and fades out by about 15 cm.
4. Turn **Setup** off. Move the locator: the skin near it follows,
   smoothly less with distance; the rest of the arm stays. Bend a joint:
   the arm still bends as before.
5. Open **Fill by Distance** again, Radius 5 cm, **OK**: the patch that
   follows is smaller. Cmd+Z brings the wider one back.
6. Right-click the locator under the Skin row: **Disable** stops it
   moving the skin, **Enable** brings it back. **Remove Influence** is
   greyed outside Setup with the reason; in Setup it removes the row and
   the arm deforms by its joints alone.
7. Add a muscle (Add Muscle), add it as an influence of the arm and fill
   it: moving or rotating the muscle item carries its patch of skin
   rigidly; changing the muscle's Radius does not.
8. Delete an influence locator from the Items list: the skin settles back
   onto its joints. Cmd+Z restores the pull.
9. Save, close, reopen: influences, weights and the moved skin are as
   saved.
