## Build log

- Cloud CI's Linux and macOS jobs may run 90 minutes instead of 60. PR #2630's
  Linux run passed every step and was then cancelled at 60:00, and `main`'s
  macOS run hit the same limit (branch ci-time-limit). The slow test step
  itself isn't made faster here.
