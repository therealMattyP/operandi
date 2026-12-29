## What's new

- **Curve, B-Spline, Bezier, Pen and Sketch draw on a tilted work plane.** Every click lands on the plane, and the Position fields count along it from its centre, the same as for new shapes.

## Build log

- Curve tools and the Pen on a fixed work plane (#2306, WPT-17 to WPT-17h). The tools still keep world points; `create_tools/shape_plane.rs` places the clicks and converts what the panels show. A Pen point off a fixed plane keeps its height when dragged (WPT-17e). Sketch no longer rounds the points after the first (WPT-17d). Not measured: dragged Bezier handles (`docs/questions/shapes-on-work-plane.md`, WPT-Q01).
