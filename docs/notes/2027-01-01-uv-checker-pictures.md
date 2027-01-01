## What's new

- **UV Checker** can show other pictures: **Numbered Color**, **Arrows**, **Plain Check**, **Fine Check**, **Lines**, or a picture of your own. Pick one under **Checker Image** in the view's Viewport Properties. Each 3D view keeps its own.
- **UV Checker** shows nothing when no UV map is selected, instead of picking a map for you.

## Build log

- #3151, second half: rules UVC-05, 11, 12, 14, 16 and 18. `graphics/checker_picture.rs` makes or reads the pictures, `graphics/gpu/checker_pictures.rs` keeps up to four on the card in a storage buffer (the fill shader has no texture to spare), `viewport_properties/checker_image.rs` has the rows and `operandi.view3d.checkerImage`. Ours, not measured: which pictures (UVC-06), and the UV view showing the same one as the first 3D view with the checker on. Not built: a polygon whose material reads an image still shows the check through that material's map.
