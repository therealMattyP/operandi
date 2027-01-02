## What's new

- **Clone** starts every stroke at its source again, until you
  **Control**-click a new one. Before, later strokes kept the first stroke's
  distance.
- The source of **Clone** stays on the model when you turn, move or zoom the
  view. If it is hidden or outside the view, nothing is painted and a note
  says why.
- **Clone** shows its crosshair in the UV view too.

## Build log

- CLN-01..06 (branch clone-strokes-restart-at-source); replaces PNT-96's kept
  offset and PNT-97's crosshair. `painting_ui/painting_clone.rs`:
  `CloneSource`, `clone_source_at`, `uv_clone_source_at`. Tests:
  `painting_clone_tests.rs`.
- Open: docs/questions/clone-brush.md. Not hand-checked.
