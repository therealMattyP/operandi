<!-- help-ids: operandi.view3d.toggleTransparency, operandi.view3d.advancedTransparency, operandi.view3d.advancedTransparencyCull, operandi.view3d.advancedTransparencyDepth, operandi.view3d.advancedTransparencyLayers ; template: panel ; since: 0.1.0 -->
# Advanced viewport transparency

Open **Viewport Properties** with **O** and go to the **Lux Options** tab.

Enable **Show Material Transparency** in Display preferences and use **Full**
materials. Choose **Correct** if transparent objects cross or have overlapping
surfaces. **Shallow** can reduce the work when the closest layers are enough.
The viewport uses **Fast** when graphics memory is tight or its graphics
adapter cannot allocate the required multisampled targets.

Correct uses straight-through coloured glass. Fast also shows the existing
viewport refraction approximation. Ghost and X-ray appearance use the
separate **Transparency Overrides** controls.

**Ctrl+Numpad 7** switches the active meshes, in the view under the pointer,
between Normal and the last of **Ghost** and **X-Ray** you used there. It does
the same as clicking the Transparency button at the top of the view.

| Setting | What it does |
| --- | --- |
| **Material Transparency** | In Full materials, **Off** draws transparent materials as solid. **Fast** uses the standard object sort and is the default. **Correct** sorts overlapping transparent surfaces at each pixel. |
| **Peeling Depth**, **Peeling Layers** | In Correct, **Full** sorts every visible depth. **Shallow** keeps the chosen number of layers nearest the camera. |
| **Cull Transparent Back Faces** | Hide back-facing polygons of transparent materials in Fast and Correct. Both sides are visible by default. |

The same two panes cross in both pictures. In Correct, the amber pane is in
front on the left and the blue pane is in front on the right.

| Fast | Correct |
| --- | --- |
| ![The blue pane draws across the crossing](../images/viewport-transparency-fast.png) | ![Amber is visible in front on the left and blue on the right](../images/viewport-transparency-correct.png) |
