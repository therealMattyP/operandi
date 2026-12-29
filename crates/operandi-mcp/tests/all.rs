//! Every bridge integration test in one test program, as in
//! operandi-core/tests/all.rs.
//!
//! Each `tests/*.rs` file used to build as its own program: 40-odd links of
//! a 340 MB binary, about 15 GB in all, on every core change. GitHub's Mac
//! (7 GB of memory) spent its whole hour linking them and never got to run a
//! test (2026-12-27). Here they are modules of one program.
//!
//! `autotests = false` in Cargo.toml stops Cargo from also building each file
//! alone, so a new file must be listed below, in sorted order:
//! `every_test_file_is_listed` fails, naming the line to add, until it is.
//! Run one file's tests with `cargo test --locked --workspace -- <file>::`.
//!
//! The tests share one process, so a temporary folder's name needs its own
//! word besides the process id, and a test that changes the process itself
//! (an environment variable) belongs in [`OWN_PROGRAM`].

#[path = "acs.rs"]
mod acs;
#[path = "animation.rs"]
mod animation;
#[path = "attach.rs"]
mod attach;
#[path = "bridge.rs"]
mod bridge;
#[path = "bridge_requests.rs"]
mod bridge_requests;
#[path = "bridge_true_answers.rs"]
mod bridge_true_answers;
#[path = "chamfer_edit_cases.rs"]
mod chamfer_edit_cases;
#[path = "curve_extrude_run.rs"]
mod curve_extrude_run;
#[path = "headless_render.rs"]
mod headless_render;
#[path = "hero_gaps.rs"]
mod hero_gaps;
#[path = "ik.rs"]
mod ik;
#[path = "instancer_copies.rs"]
mod instancer_copies;
#[path = "kit_edit.rs"]
mod kit_edit;
#[path = "kits.rs"]
mod kits;
#[path = "layout_check.rs"]
mod layout_check;
#[path = "layout_tags.rs"]
mod layout_tags;
#[path = "loop_slice.rs"]
mod loop_slice;
#[path = "material_answers.rs"]
mod material_answers;
#[path = "mcp_gaps.rs"]
mod mcp_gaps;
#[path = "mesh_check.rs"]
mod mesh_check;
#[path = "mesh_stack_says_why.rs"]
mod mesh_stack_says_why;
#[path = "meshop_channel_links.rs"]
mod meshop_channel_links;
#[path = "meshop_replica_maps.rs"]
mod meshop_replica_maps;
#[path = "oracle_replay.rs"]
mod oracle_replay;
#[path = "parity_requests.rs"]
mod parity_requests;
#[path = "pf12_edge_extend.rs"]
mod pf12_edge_extend;
#[path = "physics_cache.rs"]
mod physics_cache;
#[path = "post_effects.rs"]
mod post_effects;
#[path = "protocol.rs"]
mod protocol;
#[path = "pymeshop.rs"]
mod pymeshop;
#[path = "python.rs"]
mod python;
#[path = "references.rs"]
mod references;
#[path = "rig.rs"]
mod rig;
#[path = "scene_building.rs"]
mod scene_building;
#[path = "scene_info_bounds.rs"]
mod scene_info_bounds;
#[path = "scene_info_parts.rs"]
mod scene_info_parts;
#[path = "script_bridge_calls.rs"]
mod script_bridge_calls;
#[path = "script_parity.rs"]
mod script_parity;
#[path = "scripted_scene_gaps.rs"]
mod scripted_scene_gaps;
#[path = "shading.rs"]
mod shading;
#[path = "still_life_gaps.rs"]
mod still_life_gaps;
#[path = "transform_options_run.rs"]
mod transform_options_run;
#[path = "validation.rs"]
mod validation;

/// Files that stay programs of their own (`[[test]]` in Cargo.toml):
/// `headless_render_kit` sets an environment variable.
const OWN_PROGRAM: &[&str] = &["headless_render_kit"];

#[test]
fn every_test_file_is_listed() {
    let listed: Vec<&str> = include_str!("all.rs")
        .lines()
        .filter_map(|line| line.strip_prefix("mod ")?.strip_suffix(';'))
        .collect();
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests");
    let mut files: Vec<String> = std::fs::read_dir(&dir)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.extension().is_some_and(|e| e == "rs"))
        .map(|path| path.file_stem().unwrap().to_str().unwrap().to_owned())
        .filter(|name| name != "all" && !OWN_PROGRAM.contains(&name.as_str()))
        .collect();
    files.sort();
    assert_eq!(
        listed, files,
        "tests/all.rs must list every tests/*.rs file, sorted, as\n#[path = \"<file>.rs\"]\nmod <file>;"
    );
}
