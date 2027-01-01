## What's new

- An item a kit draws (an SDF Object, for example) no longer turns into its dashed box while you drag one of its values or shapes quickly. It follows the drag, a few frames behind when the kit needs longer.

## Build log

- Found in a test of the ray marched kit surfaces on an M1 Max: with a change every frame (about 9 ms), every answer came for a value the scene had left, and `kit_item_draw.rs` showed only answers for the wanted key. Two such answers also pushed the shown one out of the two kept. A late answer is now shown unless the wanted one shows already, and an answer wanted again (undo) moves to the front so a late one can't push it out. Still one request per item at a time. Tests: `a_drag_faster_than_the_kit_follows_behind_and_never_shows_the_box` and `an_answer_that_comes_after_an_undo_does_not_replace_the_wanted_one`. Not hand-checked.
