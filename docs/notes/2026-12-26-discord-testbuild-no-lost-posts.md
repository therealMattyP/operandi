## Build log

- The Discord updates workflow no longer uses a concurrency group: GitHub
  keeps one waiting run per group and cancels older waiting ones, which
  dropped the 2026-12-26 "New test build" post (run 51960474119 cancelled
  with no jobs). `.github/workflows/discord-updates.yml`. Not tested on a
  real release edit yet; the next test build will show it.
- The post reads every commit in the range, not just the first 250: the
  compare API pages past that. 34da67218..f4e02968c (324 commits) now lists
  73 changes instead of 60 (dry run). `scripts/discord-updates.py`
  `compared_commits`.
