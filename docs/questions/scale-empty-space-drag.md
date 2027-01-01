# Scale: drags in empty space (CSC-01..32)

- **CSC-Q01 (open).** Which axis a drag scales when an axis runs diagonally on
  screen. Ours leaves out the axis pointing most into the view; of the other
  two, the one nearest to sideways follows the sideways part. This is our own
  choice, close to how Move's Ctrl drag picks (`viewport/scale_haul.rs`).
- **CSC-Q02 (open).** Automatic Action Center: measured, a Ctrl drag scales
  about the point you press (CSC-11). Ours only moves the centre there, for
  every transform tool (#145).
- **CSC-Q03 (open).** Ctrl+Shift with Scale in Edge mode, off the handles: does
  it scale the new edges evenly, or as CSC-01? Ours scales them evenly
  (DT-20 measured one sideways drag: 132 %).
- **CSC-Q04 (open).** Scale in a UV view, in empty space and with Ctrl. Ours
  scales U and V together and ignores Ctrl, as before.
- **CSC-Q05 (open).** Ctrl on Scale's two-axis circles. Ours has no effect, as
  before.
