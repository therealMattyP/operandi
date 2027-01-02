## What's new

- In the **UV view**, the **Freeform** and **Rectangle** lassos now select
  polygons, edges and points on what the **Mesh Stack** made.

## Build log

- UV view lasso on a Mesh Stack (#3190, MSU-25..29a, branch
  uv-lasso-freehand). `uv_lasso` lets both styles through in every mode;
  Circle and Ellipse wait for measuring (MSU-Q01). Tests:
  `uv_view/stack_tests.rs`. Not hand-checked.
