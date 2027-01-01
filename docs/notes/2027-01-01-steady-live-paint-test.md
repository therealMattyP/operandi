## Build log

- `a_stroke_paints_live_and_is_one_undo_step` depended on timing: the scene
  takes about 30 pictures a second during a stroke, and paint is bright
  enough for the check only from about the ninth of 19 moves. When no picture
  falls in the second half, the test fails. It now waits until a picture is
  due, as `painting_uv_tests.rs` already does (branch
  steady-live-paint-test). Test only.
