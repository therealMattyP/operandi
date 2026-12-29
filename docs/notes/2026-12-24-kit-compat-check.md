## Build log

- Published kits check (`scripts/kit-compat.sh`, kit platform design 1.7):
  installs, turns on, uses and removes the 7 published kit repositories at
  fixed commits plus the kits in this repository, and compares what each one
  registers and answers with `fixtures/kit-corpus/report.txt`. Cloud CI runs
  it. Test: `published_kits_report` in `kits/kit_compat_tests.rs`. Not
  covered: kits talking to a running Octane, Plasticity, Arnold or 3Delight,
  and the STEP helper (its Linux build doesn't start).
