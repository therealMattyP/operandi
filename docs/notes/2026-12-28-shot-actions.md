## What's new

- **Shots** can pick an action for each actor. Choose the actor under **Show
  Actor**, then pick its action per shot. Entering the shot plays it, leaving
  brings the old one back, and **Render Marked** renders each shot with its
  own action.
- Entering or leaving a shot that moves the current frame now also moves the
  animation there.

## Build log

- Actions per shot (branch shot-actions): `Shot::actions`, `Shots::actors`,
  `Before::actions` in `shots/shot_list.rs`, switched in
  `shots/shot_activate.rs` `play`. CSV columns `action:Robot`, template word
  `{Robot}`, commands `operandi.shot.showActor` and `hideActor`. Saved data:
  `shot_actions.feature`. Tests: `tests/shots.rs`,
  `shot_renders_play_each_shots_action`. Open choices: SHOT-Q7..Q10 in
  `docs/questions/shot-actions.md`.
