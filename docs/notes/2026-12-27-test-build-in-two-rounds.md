## Build log

- GitHub's Linux and Mac test builds run in two rounds, the libraries' tests
  and then the rest (`scripts/test-parts.py` `build_rounds`). In one, the
  three biggest programs could compile at the same time and need more memory
  than the machine has. That is the likely reason the first run on main after
  the split ran into its 45-minute limit.
- The Mac job keeps its build cache when it fails or runs out of time. It
  never succeeded, so it never had one and started from nothing each time.
