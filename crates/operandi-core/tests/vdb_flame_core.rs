//! A VDB Volume's Flame Core (volume.rs): the hottest part of the fire
//! glows in a colour of its own. Channels, the range check, and saving
//! it as its own scene feature.
use operandi_core::channels::{self, Target};
use operandi_core::item_list::AddItemKind;
use operandi_core::*;
use serde_json::Value;

fn new_volume(e: &mut Editor) -> u64 {
    e.dispatch(Command::AddItem(AddItemKind::Volume)).unwrap();
    e.scene.selection.item.unwrap()
}

#[test]
fn flame_core_is_off_by_default_and_set_by_its_channels() {
    let mut e = Editor::default();
    let id = new_volume(&mut e);
    let t = Target::Item(id);
    assert_eq!(channels::get(&e.scene, t, "vdbFlameCore").unwrap(), "0");
    let steps = e.history.undo.len();
    channels::set(&mut e, t, "vdbFlameCore", "30%").unwrap();
    channels::set(&mut e, t, "vdbCoreColor", "0,0.25,1").unwrap();
    assert_eq!(e.history.undo.len(), steps + 2);
    let v = e.scene.item(id).unwrap().volume.clone().unwrap();
    assert!((v.core - 0.3).abs() < 1e-9);
    assert_eq!(v.core_color, [0.0, 0.25, 1.0]);
    assert!(channels::set(&mut e, t, "vdbFlameCore", "150%").is_err());
    assert!(channels::set(&mut e, t, "vdbCoreColor", "-1,0,0").is_err());
    assert_eq!(e.history.undo.len(), steps + 2);
}

#[test]
fn flame_core_saves_as_its_version_and_older_files_refuse_it() {
    let version = scene_features::version_of("flame_core").expect("a feature");
    let mut e = Editor::default();
    let id = new_volume(&mut e);
    let plain: Value = serde_json::from_slice(&persistence::encode(&e.scene).unwrap()).unwrap();
    assert!(plain["version"].as_u64().unwrap() < u64::from(version));
    let text = plain.to_string();
    assert!(
        !text.contains("\"core\"") && !text.contains("core_color"),
        "an unused Flame Core isn't written"
    );
    channels::set(&mut e, Target::Item(id), "vdbFlameCore", "25%").unwrap();
    let bytes = persistence::encode(&e.scene).unwrap();
    let mut doc: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(doc["version"], version);
    let back = persistence::decode(&bytes).unwrap();
    assert_eq!(
        back.item(id).unwrap().volume,
        e.scene.item(id).unwrap().volume
    );
    doc["version"] = (version - 1).into();
    let older = serde_json::to_vec(&doc).unwrap();
    let refused = persistence::decode(&older).unwrap_err();
    assert!(refused.contains(&version.to_string()), "{refused}");
}
