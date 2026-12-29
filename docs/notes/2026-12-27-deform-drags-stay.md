## What's new

- **Element Push** and **Soft Drag** keep what you did when you go on to
  another element or another place. Before, the next drag undid the last one
  or moved things twice as far.
- **Soft Drag** stays open after a drag that caught no points. It used to
  turn into a plain Move.
- With a **Soft Selection** tool or **Soft Drag** open, you can change the
  selection with a command or shortcut. The tool carries on with its settings.
- **Move**, **Rotate** and **Scale** with an **Element** falloff also keep
  each drag.

## Build log

- #2721. Element Push: picking another element rebases the live Push and
  resets its Distance (`start_fresh_push`). The pushes stay tweaks of one
  session: Undo steps back one at a time, Cancel takes them all back, Drop
  leaves one step. A tweak now also remembers the picked element.
- Soft Drag and the Element falloff: moving the falloff re-applied the last
  drag with the new weights (#741). A press now forgets that step first
  (`forget_transform_step`); edits in the falloff panel still reweight it.
- `keep_drags_before_press` replaces four copies of Drop + activate, which
  lost an open preset.
- UIC-307: `restart_command` now covers rows with a Screen or Soft Selection
  falloff. Rows whose falloff is fitted, painted or picked still refuse.
- Tests: `tools/deform_drags_stay_tests.rs`. Not hand-checked.
