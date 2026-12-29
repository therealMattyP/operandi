# Renderer kits slice A — GUI check (about 10 minutes)

QA build from branch `claude/project-thread-46wfff`. The example renderer
kit lives in `examples/kits/snapshot_preview`.

1. Build and install the example kit: in a terminal run
   `examples/kits/snapshot_preview/build-kit.sh`, then in Operandi's
   command line `operandi.kit.install path:{<source>/examples/kits/snapshot_preview}`
   and `operandi.kit.enable id:snapshot_preview`. The status line says
   the Renderer choice offers Snapshot Preview.
2. New scene, add a cube and a camera (set it as the render camera) and a
   directional light. Select **Render** at the top of the Shader Tree;
   the **Settings** tab starts with **Renderer** (Cycles).
3. Pick **Snapshot Preview**. Noise Threshold, the Ray Depth rows,
   Maximum Radiance and the Global Illumination tab grey out in place;
   hovering one says "Used by Cycles". Maximum Quality stays live.
   Ctrl+Z puts the choice back to Cycles; Ctrl+Shift+Z picks it again.
4. Open the Preview: its status bar ends "Preview uses Cycles; Snapshot
   Preview previews come in a later update." and it renders with Cycles.
5. Press F9. The Render window shows "Tracing" and a percentage, then a
   flat-shaded grey cube on a transparent background. The status line
   names the kit device and its "… triangles" note. Add a Depth Render
   Output and render again: the Depth output shows. Add a Cryptomatte
   output: the status line says "Snapshot Preview doesn't make:
   Cryptomatte".
6. Cancel mid-render: set the Render item's frame to 4000 × 3000, press
   F9, then Cancel after a second. The render stops within about five
   seconds and keeps the rows it had, marked "(cancelled)" on the status
   line.
7. Render Range over 3 frames with the cube keyed moving: three numbered
   pictures, each with the cube in its place.
8. Save the scene. Turn the kit off (`operandi.kit.disable
   id:snapshot_preview`): the Renderer shows `snapshot_preview.preview
   (missing)` in red; F9 says the scene renders with a kit that isn't
   installed or is turned off.
9. Close and reopen the scene with the kit still off: it opens, the
   Renderer is still the missing one, and saving keeps it. Turn the kit
   on again: the choice shows Snapshot Preview and F9 renders.
