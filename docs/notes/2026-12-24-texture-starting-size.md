## What's new

- A new texture sizes itself to the model. Patterns such as **Wood** and
  **Noise** start at a tenth of the longest side of the shapes they are on, and
  a **Gradient** fills them. They used to be 1 m, so a small prop showed one
  flat colour. Textures in saved scenes stay as they are.

## Build log

- AI skills testing, fourth and fifth lists (branch texture-starting-size, on
  top of findings-materials). `Scene::size_new_locator`, called where a new
  layer gets its locator; it reads the box Auto Size uses. Measured: MLF-Q05 in
  docs/questions/materials-findings-2026-12-24.md.
- A part whose shape comes only from its Mesh Stack has no box, so its texture
  starts at 1 m.
- The bridge's "texture far bigger than the part" hint is gone, as it can't
  happen any more.
- Not hand-checked.
