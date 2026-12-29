## Build log

- One note file per pull request instead of lines in `PROGRESS.md` and
  `CHANGELOG.md` (the maintainer, 2026-12-24, branch pr-note-files).
  `scripts/notes.py` checks, lists and, at a release, folds them into the
  two old files; `scripts/release.sh` stops when that step was missed.
  Replaying 700 merges from December without the union rule (as GitHub
  merges), the two files clashed in 115 and were the only clash in 66.
  Next: `SPECIFICATION_QUESTIONS.md` (59 of the 700).
