## What's new

- **Checker** in the UV view now shows the check on your models in the 3D views too, not only behind the UVs. To switch it in one 3D view alone, use **UV Checker** in that view's Analysis list.

## Build log

- #3151: the UV view and the 3D views each had a Checker switch of their own, so pressing the UV view's left the model plain. Its button now sets every 3D view (`uv/uv_checker_ui.rs`, applied after all views are drawn). Tests: `uv_checker_tests.rs`. The 3D view's own switch was checked in the running app and works.
