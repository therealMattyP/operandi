## What's new

- Lessons: Show Me rings the button, shows its key and leaves the result up until
  you click, so a step that only opens a tool can't be missed (#3233).
- Lessons: Previous Step, and a click on any step in the list goes there (#3237).
- Lessons: a small tick at the end, then the next lesson or Back to My Scene
  (#3232).

## Build log

- Each step keeps the person's own scene from when it began (`lesson_steps.rs`).
  The page scrolls its buttons back into view when a step's words push them out.
