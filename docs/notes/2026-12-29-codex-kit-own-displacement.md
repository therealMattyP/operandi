## What's new

- Renderer kits can now ask to apply displacement themselves. Existing kits keep the usual displacement from Operandi.

## Build log

- The renderer list and render snapshot carry `renderer_displacement` (#2842). Tests cover discovery, a shared mesh with instances, and a moving live camera. Checked final render, Preview and the viewport with an opted-in kit. Static declarations still use host displacement.
