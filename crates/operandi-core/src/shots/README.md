# `shots/`: the shot list (core)

One row per shot: code, name, camera, frame range, the pass it picks in
each pass group and the action it plays of each actor shown as a column, note, status, and render names from a
template. It sits on top of Render Passes
([`render/render_passes.rs`](../render/render_passes.rs)). The panel lives
in the app's [`render/shots_ui.rs`](../../../operandi-app/src/render/shots_ui.rs).

## Start here

- `shot_list.rs`: the saved data (`Scene::shots`, native v182;
  actions: scene-features/shot_actions.feature) and the
  limits a file is checked against.
- `shot_activate.rs`: entering and leaving a shot, and `sync` (run after
  every undo step), which drops picks of deleted passes,
  cameras, actors and actions.
- `shot_commands.rs`: the `operandi.shot.*` commands.
- `shot_csv.rs`: the list as CSV, both ways, matched by shot code.
- `shot_render.rs`: pass combinations, output name templates and the
  batch runs the app's pass renderer plays.

## How it fits

- **A shot only picks, it never stores changes.** Entering one activates
  its pass in each shown group, sets the render camera and the scene
  range. Editing a light afterwards edits the scene or the active pass,
  as without shots, so every shot that picks that pass sees the change.
- **Actions** (`Shot::actions`): an actor the shot picks nothing for plays
  what it played before the first shot, not what the last shot picked.
  `Before::actions` holds that. Edits without a key are kept in the action
  they were made in, as after any switch (AA-26).
- Leaving puts the range, render camera and actions back; passes stay
  switched, as after any pass switch.
- Several passes picked in one group render once per combination
  (product stills); `skip` leaves combinations out.
- CSV lists inside a cell use `|` (`Oak|Walnut`), never the field
  separator.

## Testing

- `tests/shots.rs`. Run: `cargo test --locked --workspace -- shots::`.

## Gotchas

- `Shot::passes` and `Shot::actions` keep picks for a hidden column;
  entering and rendering only use shown ones (`Shots::groups`, `actors`).
- An active pass on an animated channel steps aside while the action or
  the time changes (`covering_passes`); otherwise the pass would take in
  the new action's value.
- Spec questions: SHOT-Q1.. in docs/SPECIFICATION_QUESTIONS.md.
