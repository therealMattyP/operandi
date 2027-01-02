## What's new

- **Lessons** in the Tips window and panel teach a tool by having you use it, one step at a time, in a practice scene of their own. **Show Me** does a step and undoes it again, **Show the Rest** does all that are left, a hint says so when a step goes wrong, and you choose how much it tells you. The first lesson is **Bevel**.

## Build log

- UIC-334, branch tips-lessons. `window_layout/tips_window/lesson.rs` reads `assets/lessons/*.json`, `lesson_play.rs` plays them, `lesson_ui.rs` draws them; `files/scenes.rs` `open_practice_scene`. How to write and mend a lesson: `assets/lessons/README.md`. `every_lesson_plays` only warns when a change breaks a lesson (`OPERANDI_LESSONS_STRICT=1` and the nightly run fail on it), and the app leaves that lesson off the list. Not built yet: pointing at the button, the F1 card, the moving hand. The format, hints included, is settled with Leonard; `a_rim_and_a_recess_can_be_written` keeps Leonard's two-bevel lesson possible. Check one lesson: `OPERANDI_LESSONS_STRICT=1 scripts/check-fast.sh every_lesson_plays`.
