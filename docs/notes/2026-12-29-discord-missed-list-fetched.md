## Build log

- The 51a15f884 test-build post still left out the five pull requests in `scripts/discord-missed-prs.txt`: the "Discord updates" workflow fetches only the files it names, and the list wasn't one of them. It is now, and only test-build posts read it, so the "Just landed on main" posts don't repeat them. Checked with dry runs in a folder holding only the files the workflow fetches.
