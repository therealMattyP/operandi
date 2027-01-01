## What's new

- **Cycles in the viewport**: meshes no longer disappear while you edit them. The wire and selection stay visible, and when Cycles can't draw a sharp picture in time the view uses regular shading until you pause.

## Build log

- Meshes left the Cycles view during a drag (Jason, 2026-12-31).
  `render/cycles_view.rs`: every scene change dropped the picture and any on
  its way, and an empty one covered the raster fill meanwhile. A drag changes
  the scene faster than Cycles draws, so the view stayed empty. Now a quick
  edit keeps the picture, waits for one picture per restart (as orbiting
  does), and hands over to the regular shading once the picture is 300 ms
  behind the edit (`EDIT_LAG`). Cycles goes on unseen and takes over again,
  mid-drag too, as soon as a picture comes within 150 ms. The mesh export may
  take 50 ms (was 20; it runs on the worker). The empty cover
  picture is gone. While the regular shading stands in, Wireframe groups (new views' inactive meshes) keep a surface.
  Coarse pictures made a drag unreadable (Jason tried it), so an edit of a
  shape (`shape_changed`) asks for full-size pictures of one denoised sample
  and draws the overlays with them; materials and lights still use blocks.
  Timing: ignored test `cycles_view_edit_drag_timings`.
