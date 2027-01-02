## What's new

- **Instances** follow along while you edit: drag a point, run a tool or
  sculpt on a mesh, and every instance of it changes with it, before you let
  go.

## Build log

- Mesh Instances show an edit in progress (#3167, branch live-instances).
  `duplication/instance_live.rs`, read by `Editor::evaluated` for the views
  and renders; the document, undo, picking and saving are unchanged. Tests:
  `instance_live::tests`, `instances_follow_a_stroke_in_progress`. Timing:
  `edited_instances_frames`. Snapping and picking during a drag still use the
  instances as they were before it. Not hand-checked.
