## What's new

- **Driven actions**: play an action again and again over another one, such
  as a blink over a walk. **Actions > Driven** makes a driver channel and keys
  it forwards or backwards. Driven actions in **LXO scenes** come in too.

## Build log

- Driven actions (spec DA-01..17, AF-06, branch driven-actions):
  `operandi.drivenAction.*` and `operandi.action.move`. A driver is a
  percentage user channel whose item is the action's id. `anim/driving.rs`
  picks which run plays a channel at a time, `anim/actors/driven.rs` finds the
  runs and makes the edits, `lxo/actor_import.rs` reads them, saved with
  `driven_actions.feature`. The menu is
  `crates/operandi-app/src/anim/driven_actions_menu.rs`.
- Ours on purpose: the Graph Editor lists the drivers of the selected items'
  actor, and the timeline shows them only once they are selected, so moving
  an item's keys never moves a driver's by accident.
- Not built: a channel link into a driver doesn't play the action
  (docs/questions/actors-actions.md).
