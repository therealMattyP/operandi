## Build log

- Outside crates are optimised in dev and test builds (`Cargo.toml`,
  `[profile.dev.package."*"]`), so the tests run faster. The first build in
  a new build folder takes longer; later ones don't. No test changed.
