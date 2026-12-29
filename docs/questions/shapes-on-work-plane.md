# Making things on a fixed work plane

- **WPT-Q01 (answered 2026-12-25, WPT-17 to WPT-17h; built).** A click with
  Curve, B-Spline, Bezier, Pen or Sketch lands on the tilted plane, and the
  point fields count along it from its centre. A dragged point keeps its
  height above the plane.
  Not measured: pulling out or dragging Bezier handles (WPT-17g), and
  rounding at other zooms. Handles move parallel to the plane, as they did
  on a flat one, and steps are our own rounding. In flat views points land
  on the plane as in Perspective; the reference turns those views onto the
  plane instead and ours don't (WPT-17h, GS-Q4).
- **WPT-Q02 (answered 2026-12-25, WPT-18 to WPT-19h; built).** New geometry
  mirrors across the plane's own X, Y or Z in the world, whatever the Work
  Plane option says and whichever item it goes in. Edits follow the option:
  off is the item's own axis, on is the plane's.
  Three choices are ours, because the reference disagrees with itself: every
  new shape uses Offset (there, only points and curves do); mirrored points
  with the option on are plain mirror images; and in a moved or turned item
  the option uses the plane where it is drawn.
  Open, so these edits stay as they were with the option on (the plane's
  centre, the item's own axes, no Offset): a scaled or parented item; Y, Z or
  an Offset in a turned item; an Arbitrary axis on a tilted plane. Also open:
  whether an Arbitrary axis divides Offset by the vector's length, as the
  reference does. Ours is a plain distance.
- **WPT-Q03 (measured, not built).** The one-shot New Vertex command counts
  in the item's own coordinates (WPT-17a). Operandi reads them as world
  coordinates (2026-12-25). The work plane plays no part in either.
