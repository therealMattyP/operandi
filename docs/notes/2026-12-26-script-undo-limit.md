## What's new

- One **Undo** takes back everything a script did, however long it was. A
  script with more than 100 changes used to be undone only partly, and it
  pushed your earlier steps out of the undo history.

## Build log

- #2219. While a script is answered (`Script::pump`), `History::open_group`
  marks where it began. The history limits count its steps as one, and join
  its oldest steps where they used to drop them (`undo_history.rs`
  `trim_to_max_undo_level`, `join_oldest_of_group`; the memory budget too).
- `History::dropped_mark` replaces the guess whether Cancel can still take a
  script back; a canceled script past the limit now is taken back whole.
- Not covered: steps you make yourself while a script runs over several
  frames still trim as before, and `cmds.batch` with more commands than Max
  Undo Levels has the same old limit.
- Tests: `a_script_longer_than_the_undo_limit_is_one_whole_step`,
  `a_script_past_the_undo_memory_budget_is_one_whole_step`,
  `undo_inside_a_long_script_takes_back_one_command`,
  `one_undo_takes_back_a_script_of_300_steps`.
