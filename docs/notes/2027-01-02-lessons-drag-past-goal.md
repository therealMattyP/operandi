## What's new

- Lessons: a drag that only passes the goal no longer finishes the lesson. It is
  done when you let go (#3227).

## Build log

- The last step of a lesson counts once no mouse button is down. Earlier steps
  still get their tick during the drag and lose it again on the way past; the
  scene that Previous Step brings back for them stays the one before the drag.
