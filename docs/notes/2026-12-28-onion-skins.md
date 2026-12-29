## What's new

- **Onion skins**: see an actor at earlier and later times as see-through
  copies in the 3D view, at every few frames, at its keys or at time markers.
  **Onion Skins** in the Actors row under the timeline has the settings. They
  come in from **LXO scenes** too.

## Build log

- Onion skinning (spec OS-01..14, AF-12, AF-13, branch onion-skins):
  `operandi.onionSkin.*` and `operandi.view3d.showOnionSkins`.
  `anim/actors/onion.rs` holds the settings and picks the times,
  `duplication/onion_shapes.rs` poses the scene at each and takes the shapes,
  `lxo/actor_import.rs` reads them, saved with `onion_skins.feature`. In the
  app, `anim/onion_view.rs` decides which view shows what and when it is
  worked out again, `graphics/onion_gpu.rs` draws the meshes and
  `anim/onion_skins_bar.rs` is the popover.
- Ours on purpose: a hidden item gets no copies, and where a copy's face lies
  on the live mesh's the live mesh wins, so nothing flickers. Both are the
  spec's recommendations.
- Markers of the current actor and its active action show in the timeline.
