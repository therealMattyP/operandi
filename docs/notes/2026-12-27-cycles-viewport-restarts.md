## What's new

- **Cycles** in the viewport no longer starts over when you haven't changed anything.
- Orbiting in **Cycles** shows more pictures per second in scenes whose shaders have their own light or shadow settings.
- On a Mac, a long first **Cycles** start now says that it can take a few minutes.

## Build log

- `render/cycles_view.rs` `scene_serial` compares the items when only their stamp moved. The idle
  packer's `keep_open` borrows the item list mutably, so it takes a new stamp with equal items; that
  restarted the live session and exported the scene again. Test:
  `cycles_view_restarts_for_changed_items_only`.
- `live_worker.rs` keeps the scene's lighting (`operandi_cycles::SceneLighting`) with the mesh export.
  `link_sets` read every polygon on each camera move when a Shader item had its own light rule. Test:
  the export count in the live session test.
- `preparing_text`: a longer note after 5 s without a first picture, on macOS only. Measured on an M1
  Max: 277 s for a new app identity with an empty Cycles cache, 1.5 s for the next start.
