# Lock flat views: GUI checklist (2026-12-22)

Spec: LV-01..37. Start with a quad: Top, Perspective, Front, Right.

1. Top, Front and Right each show an open padlock left of Pan; Perspective
   has none. Hover it: the tooltip names the click and the Cmd/Ctrl+click.
2. Pan and zoom Top, then click its padlock: it closes in the accent colour
   and Top doesn't move.
3. Click Front's padlock: Front jumps to Top's zoom and sideways place.
4. Pan Front sideways: Top follows. Pan it up: Top stays. Zoom with the wheel
   over Front: both zoom, with no lag or shake.
5. Cmd/Ctrl+click Right's padlock: it locks without moving, then follows.
6. Drag Front's Pan button and press Esc: every locked view goes back.
7. Maximise Front, zoom, restore: the others have followed the zoom.
8. Change Right to Left: it stays locked. Change it to Perspective and back
   to Right: it is unlocked.
9. Quit and reopen: the locks are as you left them, and nothing jumps.
10. Tear Front off into its own window: it still moves with Top.
