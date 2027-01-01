## What's new

- **Preview** with a kit's renderer (Storm, Dots) no longer stays on
  "Rendering" after an edit the picture doesn't show, such as moving a hidden
  mesh.

## Build log

- Preview stuck on "Rendering" with no error (branch
  preview-stuck-rendering), from a Mac merge check where
  `the_preview_follows_settings_and_edits` timed out. Three causes:
  - `render/preview_kit.rs` `KitPreview::poll` decided "finished" only when a
    picture came. An edit that changes nothing in the snapshot sends nothing,
    so no picture came; and a picture taken in before the builder had counted
    its scene never counted. It now looks on every poll. Tests:
    `an_edit_the_renderer_doesnt_see_finishes_again`,
    `a_picture_that_beats_the_builders_count_still_finishes`.
  - `operandi-kit-host/src/jobs.rs` `start_next_job` threw a kit's job away
    when Python was busy with another script. It goes back in the queue
    (`kit_jobs::put_back`). The app runs one script at a time, so this is
    mostly met in the tests, which share one Python. Test:
    `a_kit_waits_while_python_runs_something_else`.
  - Tests only: two MCP tests used Python without its `TURN` lock, and another
    test's frame could take a kit thread's post (`kit_jobs::own_posts`
    replaces `adopt_posts`).
- The Mac's own failure wasn't caught in the act: the busy Python gives the
  same message, and is the likely cause. Not hand-checked.
