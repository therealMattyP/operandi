## What's new

- **Curve Extrude** in the Mesh Stack has a **Pivot**: choose which place of the polygons sits on the curve, such as a corner, a side or the mesh's origin.
- **Angle** on a Curve Extrude step turns the polygons about the mesh's origin, and several separate polygons now move along the curve as one piece.
- **Automatic** on Curve Extrude and Curve Clone steps no longer makes far too many sections.

## Build log

- Curve Extrude and Curve Clone steps follow CURVE-EXTRUDE-SECTIONS (CES-01..51). Sections stand at the measured lengths, up to 0.65 % of the path from plain equal lengths (`live_lengths`); Automatic is `path_tools/automatic.rs`, Angle, Pivot and one stiff piece are `path_tools/live_start.rs`. All hang on `PathCurve::live`, set by the steps only: the direct tools are unchanged. New saved value `pivot` (`curve_extrude_pivot.feature`), also read from LXO. Saved scenes with these steps look different where Angle, Automatic, several polygons or a curved path is used. Compared with the measured scenes locally; own choices and open points in `docs/questions/curve-extrude.md`. Tests: `meshop_curve_sections.rs`, `lxo_mesh_op_sources.rs`. Not hand-checked.
