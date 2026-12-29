## Build log

- The Discord test-build post left out pull requests that a merge train landed and that were closed afterwards, such as Union All (#2830) on 2026-12-29. GitHub links a commit to a pull request only while it is open or merged, and a "merge main in" commit added later never lands. `scripts/discord-updates.py` now also finds a pull request by the train's "Merge PR #N into" commit, and peels later merge commits off its head before checking that its own work landed. Checked with dry runs only.
- `scripts/discord-missed-prs.txt` lists pull requests an earlier post left out by mistake, and the next post includes them. It starts with the five the 2026-12-29 post missed. Empty it once that post is out.
