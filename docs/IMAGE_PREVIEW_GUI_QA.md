# Image Preview window: hands-on checklist (IP-xx)

Start: open a scene with an Image Map layer (for example
`fixtures/viewport-image-textures/image-layers.opscene`), Shading tab.

## 1. Opening and closing (IP-01..03, IP-06)
1. Double-click an Image Map row in the **Shader Tree**: a separate
   **Image Preview** window opens with the picture fitted and centred; its
   title reads **Image Preview — <image name>**.
2. The Render window does not open, and its history strip gains no entry.
3. Double-click the same row again: the preview closes.
4. Open it, then double-click a different image layer: the same window
   shows the new picture.
5. Select the layer, double-click the **Image** field and then its preview
   square in **Properties**: each opens or toggles the preview.
6. Open the **Images** list, double-click a row: the preview shows it.
7. Move and resize the window, close it with its close button, reopen it:
   same size and place.

## 2. Looking around (IP-04, IP-05)
1. Scroll over the picture: it zooms about the pointer.
2. Middle-drag and **Alt**-drag: it pans. **Shift+Alt**-drag: it zooms.
3. Drag the **Pan** and **Zoom** buttons at the top right: same. Click
   **Fit**: the picture fits the window again.

## 3. Files (IP-07..09)
1. An sRGB PNG looks the same as in an image app (no render view
   transform).
2. Change the picture in a paint program, then **Reload** in the Images
   list: the preview shows the new pixels. **Replace…** another file: the
   preview follows.
3. Point an image at a missing file, double-click it: the window says
   **Can't read <file>: <reason>**.
