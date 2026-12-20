//! Transform stack channels and keys (#1074, lane C). Acceptance criteria:
//!
//! 1. An added entry lists `xfrm<id>.<group>.<axis>` channels, in stack order.
//! 2. Keys on them pose the entry's value at the current time.
//! 3. Reordering rows keeps the keys (they follow the entry's id).
//! 4. Deleting the entry leaves its orphan keys harmless.
//! 5. Undo of a key edit and save/reopen keep the keys.
use glam::DVec3;
use operandi_core::animation::{self, ChannelKey};
use operandi_core::time_tick::Tick;
use operandi_core::*;
use serde_json::{Map, Value, json};

fn run(e: &mut Editor, name: &str, args: Value) -> Result<()> {
    let args: Map<String, Value> = args.as_object().cloned().unwrap_or_default();
    command_exec::run(e, name, &args)
}

fn entry_editor() -> (Editor, u64, u32) {
    let mut e = Editor::default();
    e.scene.new_mesh().unwrap();
    let item = e.scene.active().unwrap().id;
    run(
        &mut e,
        "operandi.transform.addEntry",
        json!({"kind": "position", "row": 0}),
    )
    .unwrap();
    let id = e
        .scene
        .item(item)
        .unwrap()
        .transform_stack
        .as_ref()
        .unwrap()
        .extra(0)
        .unwrap()
        .id;
    (e, item, id)
}

fn entry_x(e: &Editor, item: u64) -> f64 {
    let s = e
        .scene
        .item(item)
        .unwrap()
        .transform_stack
        .as_ref()
        .unwrap();
    s.slots
        .iter()
        .find_map(|sl| match sl {
            transform_stack::StackSlot::Extra(en) => Some(en.value.x),
            _ => None,
        })
        .unwrap()
}

#[test]
fn channels_listed_keyed_and_posed() {
    let (mut e, item, id) = entry_editor();
    let name = format!("xfrm{id}.pos.X");
    let names = animation::keyable_channels(&e.scene, item);
    assert!(names.contains(&name));
    assert!(names.iter().position(|n| n == "pos.X") < names.iter().position(|n| n == &name));
    let key = ChannelKey::new(item, &name);
    assert_eq!(key.transform_part(), Some(("pos", 0)));
    // Key 0 at x = 0, then 1 s later at x = 3.
    e.key_channels(std::slice::from_ref(&key), "Key").unwrap();
    e.set_current_time(Tick::from_seconds(1.0), false).unwrap();
    animation::write(&mut e.scene, &key, 3.0).unwrap();
    e.key_channels(std::slice::from_ref(&key), "Key").unwrap();
    e.set_current_time(Tick::from_seconds(0.5), false).unwrap();
    let mid = entry_x(&e, item);
    assert!(mid > 0.0 && mid < 3.0, "posed between keys: {mid}");
    e.set_current_time(Tick::from_seconds(1.0), false).unwrap();
    assert!((entry_x(&e, item) - 3.0).abs() < 1e-9);
    // The placement follows the posed entry.
    let item_ref = e.scene.item(item).unwrap();
    let m = e.scene.local_matrix(item_ref);
    assert!((m.w_axis.x - 3.0).abs() < 1e-9);

    // Reordering the rows keeps the keys.
    run(
        &mut e,
        "operandi.transform.moveEntry",
        json!({"from": 0, "to": 2}),
    )
    .unwrap();
    e.set_current_time(Tick::from_seconds(0.0), false).unwrap();
    assert!(entry_x(&e, item).abs() < 1e-9);
    e.set_current_time(Tick::from_seconds(1.0), false).unwrap();
    assert!((entry_x(&e, item) - 3.0).abs() < 1e-9);

    // Deleting the entry leaves harmless orphan keys.
    run(
        &mut e,
        "operandi.transform.deleteEntry",
        json!({"entry": id}),
    )
    .unwrap();
    animation::repose(&mut e.scene);
    assert!(animation::read(&e.scene, &key).is_none());
    assert_eq!(
        e.scene.item(item).unwrap().transform.translation,
        DVec3::ZERO
    );
}
