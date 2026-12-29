//! Finds the private specs checkout for the spec-backed tests
//! (`build_specs.rs`), and turns the list of new saved features into Rust
//! (`build_scene_features.rs`).
include!("build_specs.rs");
include!("build_scene_features.rs");

fn main() {
    find_private_specs();
    write_scene_features();
}

/// Writes `scene_features.rs` for `src/commands/scene_features.rs`.
fn write_scene_features() {
    println!("cargo:rerun-if-changed=scene-features");
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=build_specs.rs");
    println!("cargo:rerun-if-changed=build_scene_features.rs");
    let manifest = std::path::PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());
    let numbered = read_scene_features(&manifest.join("scene-features"))
        .unwrap_or_else(|problem| panic!("scene-features/{problem}"));
    let out = std::path::PathBuf::from(std::env::var("OUT_DIR").unwrap());
    std::fs::write(out.join("scene_features.rs"), features_as_rust(&numbered)).unwrap();
}
