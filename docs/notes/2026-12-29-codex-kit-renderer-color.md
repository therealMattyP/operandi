## What's new

- Renderer kits can show three tint values as one colour field in **Renderer Settings**. Click to pick a colour or drag a component to change it.

## Build log

- Optional `color` hint on the red float (#2846). Reuse the shared colour field (UIC-58, UIC-59) and the Render Settings undo path. Test dragging, undo and redo, invalid hints, swapped keys and out-of-range data. No change to the scene format.
