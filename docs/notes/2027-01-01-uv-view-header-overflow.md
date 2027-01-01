## What's new

- In a small window, the **UV view's** top bar no longer cuts off its last buttons. The ones that don't fit, such as **Checker** and **Distortion**, are in a **»** menu at the end.

## Build log

- The UV view's header follows the mode bar's rule for running out of room (UIC-323): `uv_view/uv_header.rs`, moved out of `uv_view.rs`, with the mode bar's `shown_count`. The map button always stays. Tests: `uv_header_tests.rs`.
