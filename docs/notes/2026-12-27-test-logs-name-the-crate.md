## Build log

- `scripts/test-all.sh` (the Mac merge check and releases) names each test
  program's log and result by crate too. Two programs of the same name wrote
  over each other's, so a failure could go unseen: core's and, since the
  bridge's tests became one program, the bridge's are both called `all`. It
  also fails now when a program leaves no result. Test:
  `test_all_tells_programs_of_the_same_name_apart`.
- The split GitHub run (`scripts/test-parts.py`) already names the crate.
