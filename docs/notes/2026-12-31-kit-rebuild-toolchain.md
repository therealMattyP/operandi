## Build log

- The test that rebuilds the Rust example kit
  (`a_rebuilt_rust_kit_can_replace_the_one_that_runs`) builds a copy outside
  the repository, so rustup didn't see `rust-toolchain.toml` there and failed
  on a computer with no default Rust. `tests/kit_worker.rs` `compile_rust` now
  starts Cargo inside the repository and names the copy's `Cargo.toml`
  instead (branch kit-rebuild-toolchain). Test only.
