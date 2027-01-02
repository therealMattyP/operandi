## What's new

- Lessons: the camera goes to a step's spot when it is hidden, tiny or out of
  view, and back after the step. Move the view yourself and it stays.

## Build log

- `lesson_camera.rs`: only steps with a `mark`, and never a view through a camera
  or a light. It tries the smallest turn from which nothing hides the spot.
