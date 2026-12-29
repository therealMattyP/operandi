## What's new

- **Symmetry follows a moved or tilted work plane.** New shapes, Create points and Pen polygons mirror across the work plane's own X, Y or Z. Moving points you already have mirrors across the mesh's own axes, or across the work plane when **Work Plane** is on in the Symmetry options, now with its tilt and **Offset**.

## Build log

- Symmetry on a fixed work plane (#2306, WPT-18 to WPT-19h; `transforms/symmetry_on_work_plane.rs`). New geometry mirrors in the world, so a moved or turned item no longer moves the Pen's or Create's mirror (WPT-19f). Sphere and Cylinder used to skip the Work Plane option; all shapes now share one path. Offset is no longer greyed when Work Plane is on, because it counts there too (WPT-19b). Unmeasured cases keep the old result: `docs/questions/shapes-on-work-plane.md`, WPT-Q02.
