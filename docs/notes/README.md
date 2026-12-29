# One note per pull request

Don't add lines to `docs/PROGRESS.md` or `CHANGELOG.md`. Add one new file
here instead, so two pull requests never edit the same lines:

`docs/notes/<yyyy-mm-dd>-<branch>.md` (a `/` in the branch name becomes `-`)

```markdown
## What's new

- **Bevel** keeps its rounded corners when you change **Segments**.

## Build log

- Bevel corners follow the measured rule (BV-12, branch bevel-corners).
  `polygons/bevel.rs` `corner_ring`. Test: `bevel_keeps_round_corners`.
  Not hand-checked.
```

- **What's new** is for people who use Operandi: plain words, what they can
  do or what stopped going wrong. Leave it out when nobody using the app
  would notice.
- **Build log** is for whoever works on this next: a line or two with the
  rule or issue, the file, the tests, and what isn't checked or built yet.
- Leave out the part you don't need. A pull request with nothing to say in
  either (a typo, a dependency bump) needs no note.
- Follow-up work on the same branch edits the same note. A later pull
  request adds its own, and leaves other notes alone.

To read them: `scripts/notes.py log` or `scripts/notes.py whats-new`
(newest first), or search this folder. `scripts/notes.py check` tests the
format; cloud CI runs it. At a release, `scripts/notes.py release <version>`
moves every note into the two old files and empties this folder
([RELEASING.md](../RELEASING.md)).
