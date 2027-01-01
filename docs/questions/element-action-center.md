# Element Action Center: picking and highlight

- **ELP-Q01 (open).** ELP-26: Bend picks an element by a click too. Whether
  its spine then takes the element's axes isn't measured, so Bend still puts
  its centre where you click (`bend_view.rs`, 2026-12-31).
- **ELP-Q02 (open).** Items mode's hover was measured for a polygon only
  (ELP-15). Points and edges light up there too, because a click picks them
  (ELP-05).
