## Build log

- Discord Bug Hunter leaderboard makes a new forum post every Monday
  ("Bug Hunter leaderboard: <date>") instead of rewriting one pinned post
  (Jason, 2026-12-29). The newest is pinned and older ones are unpinned but
  kept. A same-day rerun edits that day's post. `scripts/discord-bugs.py`
  `leaderboard`, `board_title`; self-test covers the title. Not run against
  Discord yet: the first real post is the next Monday run.
