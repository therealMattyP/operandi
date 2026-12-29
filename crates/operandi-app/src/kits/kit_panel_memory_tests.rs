//! Kit panels across restarts (kit_panel_memory.rs): their values, and the
//! windows that were open.
use crate::layouts_tests::{data_root, frames, launch};
use crate::*;
use operandi_core::kit_folder::KitState;
use operandi_core::kit_panel;
use serde_json::json;
use std::path::Path;

fn turn() -> std::sync::MutexGuard<'static, ()> {
    crate::render_kit_tests::TABLE
        .lock()
        .unwrap_or_else(|e| e.into_inner())
}

/// Kit `id`, on: a number, a choice and a value it asks not to keep.
fn put_kit(data: &Path, id: &str) {
    let dir = data.join("Kits").join(id);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("kit.toml"),
        format!(
            "[kit]\nid = \"{id}\"\nname = \"Loom\"\nversion = \"1.0.0\"\napi_version = 2\n\
             licence = \"MIT\"\nauthors = [\"Tester\"]\ndescription = \"A panel.\"\n\n\
             [[panel]]\nid = \"p\"\nlabel = \"Loom\"\nstatus = \"Idle\"\n\n\
             [[panel.field]]\nkey = \"scale\"\nlabel = \"Scale\"\nkind = \"number\"\ndefault = 1.0\n\n\
             [[panel.field]]\nkey = \"mode\"\nlabel = \"Mode\"\nkind = \"choice\"\nchoices = [\"Mesh\", \"SubD\"]\n\n\
             [[panel.field]]\nkey = \"password\"\nlabel = \"Password\"\nkind = \"text\"\nremember = false\n"
        ),
    )
    .unwrap();
    let path = data.join("kits.toml");
    let mut state = KitState::read(&path);
    state.known.insert(id.into());
    state.enabled.insert(id.into());
    state.write(&path).unwrap();
}

/// Operandi started on `root`; the panel table is one per process, so a
/// restart in a test empties the kit's part of it.
fn start(root: &Path, id: &str) -> (Operandi, Context) {
    kit_panel::forget_kit(id);
    let ctx = Context::default();
    let mut a = launch(root, &ctx);
    a.load_kits();
    a.load_palettes();
    frames(&mut a, &ctx, 2);
    (a, ctx)
}

fn set(id: &str, key: &str, value: serde_json::Value) {
    kit_panel::set(&format!("{id}.p"), key, &value).unwrap();
}

fn get(id: &str, key: &str) -> serde_json::Value {
    kit_panel::get(&format!("{id}.p"), key).unwrap()
}

#[test]
fn values_come_back_after_a_restart_and_after_the_kit_was_off() {
    let _turn = turn();
    let root = data_root();
    let id = "keep_toy";
    put_kit(&root, id);
    {
        let (mut a, _) = start(&root, id);
        set(id, "scale", json!(2.5));
        set(id, "mode", json!("SubD"));
        set(id, "password", json!("hunter2"));
        set(id, "status", json!("Connected"));
        a.save_kit_panels();
    }
    let text = std::fs::read_to_string(root.join("kit-panels.json")).unwrap();
    assert!(!text.contains("hunter2"), "{text}");
    let (mut a, _) = start(&root, id);
    assert_eq!(get(id, "scale"), json!(2.5));
    assert_eq!(get(id, "mode"), json!(1));
    assert_eq!(get(id, "password"), json!(""));
    assert_eq!(get(id, "status"), json!("Idle"), "the kit sets it anew");
    // Turned off and on again, unsaved changes included.
    set(id, "scale", json!(4.0));
    a.execute(&format!("operandi.kit.disable id:{id}"));
    assert!(kit_panel::panel(&format!("{id}.p")).is_none());
    a.execute(&format!("operandi.kit.enable id:{id}"));
    assert_eq!(get(id, "scale"), json!(4.0));
    // Back at the default: nothing to keep.
    set(id, "scale", json!(1.0));
    set(id, "mode", json!(0));
    a.save_kit_panels();
    let text = std::fs::read_to_string(root.join("kit-panels.json")).unwrap();
    assert!(!text.contains(id), "{text}");
    // Removing the kit forgets its values.
    set(id, "scale", json!(3.0));
    a.execute(&format!("operandi.kit.remove id:{id}"));
    let text = std::fs::read_to_string(root.join("kit-panels.json")).unwrap();
    assert!(!text.contains(id), "{text}");
}

#[test]
fn a_changed_value_is_written_by_the_next_frame() {
    let _turn = turn();
    let root = data_root();
    let id = "frame_toy";
    put_kit(&root, id);
    let (mut a, ctx) = start(&root, id);
    set(id, "scale", json!(7.0));
    frames(&mut a, &ctx, 1);
    let text = std::fs::read_to_string(root.join("kit-panels.json")).unwrap();
    assert!(text.contains(id) && text.contains("7.0"), "{text}");
    kit_panel::forget_kit(id);
}

#[test]
fn an_open_kit_panel_window_opens_again_with_its_kit() {
    let _turn = turn();
    let root = data_root();
    let id = "open_toy";
    let hash = format!("kit.{id}.p");
    put_kit(&root, id);
    {
        let (mut a, ctx) = start(&root, id);
        a.execute(&format!("layout.window hash:{hash} open:true"));
        frames(&mut a, &ctx, 2);
        assert!(a.palette_open(&hash));
    }
    // A restart, then the kit off and on.
    let (mut a, ctx) = start(&root, id);
    assert!(a.palette_open(&hash));
    a.execute(&format!("operandi.kit.disable id:{id}"));
    frames(&mut a, &ctx, 2);
    assert!(!a.palette_open(&hash));
    drop(a);
    // Started with the kit off: its window still waits.
    let (mut a, ctx) = start(&root, id);
    frames(&mut a, &ctx, 2);
    a.execute(&format!("operandi.kit.enable id:{id}"));
    assert!(a.palette_open(&hash));
    // Closed by hand, it stays closed.
    a.execute(&format!("layout.window hash:{hash} open:false"));
    frames(&mut a, &ctx, 2);
    drop(a);
    let (a, _) = start(&root, id);
    assert!(!a.palette_open(&hash));
    kit_panel::forget_kit(id);
}
