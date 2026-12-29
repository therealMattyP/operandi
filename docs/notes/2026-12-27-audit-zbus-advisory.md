## Build log

- #2657: `cargo audit` failed on every pull request that touches
  `Cargo.lock` because of RUSTSEC-2026-0724 (zbus 5, Linux only, through
  egui's accesskit). No accesskit release uses the fixed zbus 6.9 yet, so
  `.cargo/audit.toml` ignores that one advisory, with the reason and when to
  take it out. Every other advisory still fails the job.
