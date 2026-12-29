## What's new

- **Kits are told when more things change.** A kit can now hear when the Action
  Center, work plane, symmetry, snapping, falloffs, current vertex maps, 3D
  views, layout, preferences, paint settings, item groups, Shader Tree or
  Schematic selection, selected channels or undo history change, instead of
  having to keep asking.

## Build log

- Fifteen new `operandi.on` kinds, each carrying only its cause. The app keeps
  what the matching function answers and compares it once a frame, only for
  kinds a kit listens for, and only when no drag is under way
  (`kits/kit_state_changes.rs`).
- The Action Center is compared by its mode, not the resolved centre, to keep
  the look cheap.
- A look with all fifteen listened to took about 0.4 ms (debug build, small
  scene).
- Kit sight rows and docs updated.
