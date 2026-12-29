## What's new

- **Kits can react to changes**: items added, moved or edited, the
  selection, the open tool, materials, saving and opening, playback and
  renders.

## Build log

- Kit platform design step 2, section 2.3: `operandi.on(kind, fn)`. The
  comparing is `operandi-core/src/kits/scene_changes.rs`; the app looks
  once a frame while a kit listens (`operandi-app/src/kits/kit_changes.rs`).
  Works the same for a kit in its own process; an API 4 kit's declared
  events are untouched.
- Different from the design: no 100 ms limit on a kit's function (Python has
  its own thread, and a slow kit gets several changes at once), polygon tags
  count as `mesh`, a `keys` word for animation, no `scene_closing`, one
  `render_started` and `render_finished` per picture and no `render_frame`.
  `settings_changed` comes with the kits' Preferences pages.
