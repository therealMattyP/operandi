//! Gives `operandi-mcp`'s main thread 8 MB of stack on Windows, as macOS and
//! Linux do (Windows' default is 1 MB). The headless session runs on the
//! main thread and overflowed 1 MB answering its first requests. The same
//! setting is in `operandi-app/build.rs`. With Cycles on, it also points
//! the programs at the Cycles library folder (`cycles_rpath`).
include!("../operandi-core/build_specs.rs");

fn main() {
    find_private_specs();
    cycles_rpath();
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    match std::env::var("CARGO_CFG_TARGET_ENV").as_deref() {
        Ok("msvc") => println!("cargo:rustc-link-arg-bins=/STACK:8388608"),
        Ok("gnu") => println!("cargo:rustc-link-arg-bins=-Wl,--stack,8388608"),
        _ => {}
    }
}

/// With the `cycles` feature, the headless render (`render.rs`) links
/// liboperandi_cycles. operandi-cycles' own rpath line doesn't carry over to
/// other crates, so every program here adds the library folder itself, as
/// `operandi-app/build.rs` and `operandi-icon-studio/build.rs` do.
fn cycles_rpath() {
    println!("cargo:rerun-if-env-changed=DEP_OPERANDI_CYCLES_ROOT");
    if let Ok(dir) = std::env::var("DEP_OPERANDI_CYCLES_ROOT")
        && std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows")
    {
        println!("cargo:rustc-link-arg=-Wl,-rpath,{dir}");
    }
}
