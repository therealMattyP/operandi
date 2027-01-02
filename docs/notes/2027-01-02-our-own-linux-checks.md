## Build log

- Checks (Jason, 2027-01-02): GitHub's macOS job is gone, our own pull
  requests and merge trains get only "Quick checks" there, and their full
  Linux tests run in WSL (`scripts/linux-check.sh`, started by
  `merge-train.sh --push`). Other people's pull requests keep GitHub's Linux
  tests. Which check counts: docs/CI.md. Tests in `scripts_gate.rs`:
  `linux_check_takes_only_branches_of_our_own_repository`,
  `no_pull_request_workflow_uses_our_own_machines`.
