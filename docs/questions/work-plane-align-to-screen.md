# Align to Screen: what else it turns

- **GS-Q40a (open).** GS-40b measured clicked points. Does Align to Screen
  also turn shapes (Cube, Sphere and the like), Solid Sketch, or where a
  tool's centre lands? Until it's measured those keep the automatic plane
  (`viewport/align_to_screen.rs`, 2026-12-26).
- **GS-Q40b (open).** Does Coordinate Rounding act on the facing plane? Ours
  leaves its points alone, since the plane doesn't lie on the grid.
- **GS-Q40c (open).** When the view turns halfway through a Pen draft, do the
  next points take the new view's plane? Ours keeps the first point's, as the
  Pen does without Align to Screen.
