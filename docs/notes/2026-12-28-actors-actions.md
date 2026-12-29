## What's new

- **Actors and actions**: group the items of a character into an **actor**
  and give it as many **actions** (walk, run, idle) as you like, each with its
  own animation. Pick, copy, rename, offset or import them in the new row
  under the timeline in the **Animate** layout.

## Build log

- Actors and actions (spec AA-01..36, branch actors-actions):
  `operandi.actor.*` and `operandi.action.*` in
  `crates/operandi-core/src/anim/actors/`, saved with the scene
  (`actors.feature`), carried by File > Import, joined by duplicates. The row
  is `crates/operandi-app/src/anim/actors_bar.rs` (AA-50; dialogs UIC-80..98).
  Tests: `tests/actors.rs` (the spec's cases T1 to T6 and one per rule),
  `actors_bar_tests.rs`. Not hand-checked on a Mac.
- Ours on purpose: Reset empties only the action (AA-33), a duplicated action
  keeps its Interpolation (AA-29), an item in two actors keeps the current one
  (AA-10), a refused import says why and gives values to members only (AA-32).
- Placeholder icon: Key Actor (a text button).
- Not built yet: actors from edits (AA-02), poses, layers, driven actions,
  onion skins, actors from LXO files.
