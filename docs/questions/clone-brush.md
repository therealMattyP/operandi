# Clone brush: the source (CLN-01..06)

- **CLN-Q1 (open).** The reference painted no copy in any try, so CLN-02 and
  CLN-03 rest on its public guide alone.
- **CLN-Q2 (open).** A source set in the 3D view and a stroke in the UV view,
  or the other way round. CLN-06 only says both views work the same. Until
  it's decided the stroke is refused and a note says to Ctrl+click in that
  view (`painting_clone.rs` `OTHER_VIEW`, 2027-01-01).
- **CLN-Q3 (open).** A mesh that changes shape between strokes (a pose, an
  edit). The source follows the item when it is moved, turned or scaled, but
  not its points: if the surface has left the spot, the stroke is refused as
  hidden (2027-01-01).
- **CLN-Q4 (open).** A source on one mesh and a stroke on another. As before,
  the brush only copies from the mesh it paints, so nothing is laid down.
