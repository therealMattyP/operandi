//! Locked channels (Channels list CHL-84, CHL-97) and the row menu's core
//! edits (CHL-80, 88, 91): the lock command, refusal in core, undo, save
//! and reopen, Remove Value, Select Input / Output Items and Paste's
//! compatibility rule.
use operandi_core::animation::{self, ChannelKey};
use operandi_core::*;

fn line(e: &mut Editor, text: &str) -> Result<Option<String>> {
    command_line::run_line(e, text).expect("a headless command line")
}
fn ok(e: &mut Editor, text: &str) {
    line(e, text).unwrap_or_else(|err| panic!("{text}: {err}"));
}
fn one_item() -> (Editor, u64) {
    let mut e = Editor::default();
    e.dispatch(Command::NewMesh).unwrap();
    let id = e.scene.active().unwrap().id;
    (e, id)
}
fn read(e: &Editor, item: u64, name: &str) -> f64 {
    animation::read(&e.scene, &ChannelKey::new(item, name)).unwrap()
}

#[test]
fn a_locked_channel_refuses_value_edits_until_unlocked() {
    let (mut e, id) = one_item();
    ok(
        &mut e,
        &format!("operandi.channel.lock channels:{id}:pos.X"),
    );
    assert!(e.scene.is_channel_locked(&ChannelKey::new(id, "pos.X")));
    let before = e.scene.clone();
    for text in [
        format!("transform.channel name:pos.X value:2 item:{id}"),
        format!("operandi.key.reset channels:{id}:pos.X"),
        format!("operandi.key.removeValue channels:{id}:pos.X"),
        format!("operandi.channel.paste channels:{id}:pos.X"),
    ] {
        let err = line(&mut e, &text).unwrap_err();
        assert!(
            err.contains("locked") || err.contains("Copy channels"),
            "{text}: {err}"
        );
    }
    assert_eq!(e.scene, before);
    // Reading and the other channels are fine.
    ok(
        &mut e,
        &format!("transform.channel name:pos.X value:? item:{id}"),
    );
    ok(
        &mut e,
        &format!("transform.channel name:pos.Y value:2 item:{id}"),
    );
    ok(
        &mut e,
        &format!("operandi.channel.lock channels:{id}:pos.X lock:false"),
    );
    ok(
        &mut e,
        &format!("transform.channel name:pos.X value:2 item:{id}"),
    );
    assert_eq!(read(&e, id, "pos.X"), 2.);
}

#[test]
fn lock_without_a_flag_toggles_and_is_one_undo_step() {
    let (mut e, id) = one_item();
    let x = ChannelKey::new(id, "pos.X");
    ok(
        &mut e,
        &format!("operandi.channel.lock channels:{id}:pos.X"),
    );
    assert!(e.scene.is_channel_locked(&x));
    ok(
        &mut e,
        &format!("operandi.channel.lock channels:{id}:pos.X"),
    );
    assert!(!e.scene.is_channel_locked(&x));
    e.dispatch(Command::Undo).unwrap();
    assert!(e.scene.is_channel_locked(&x));
    e.dispatch(Command::Undo).unwrap();
    assert!(!e.scene.is_channel_locked(&x));
    e.dispatch(Command::Redo).unwrap();
    assert!(e.scene.is_channel_locked(&x));
    assert!(line(&mut e, "operandi.channel.lock channels:").is_err());
}

#[test]
fn a_whole_channels_name_matches_its_parts() {
    let (mut e, id) = one_item();
    ok(
        &mut e,
        &format!("operandi.channel.lock channels:{id}:pos.Z"),
    );
    assert!(e.scene.channel_locked(id, "pos.Z"));
    assert!(!e.scene.channel_locked(id, "pos.X"));
    assert!(!e.scene.channel_locked(id + 1, "pos.Z"));
}

#[test]
fn locks_are_saved_and_older_versions_refuse_them() {
    let (mut e, id) = one_item();
    let plain = String::from_utf8(persistence::encode(&e.scene).unwrap()).unwrap();
    assert!(
        !plain.contains("\"version\": 118"),
        "no lock, no new version"
    );
    ok(
        &mut e,
        &format!("operandi.channel.lock channels:{id}:rot.Y"),
    );
    let bytes = persistence::encode(&e.scene).unwrap();
    assert!(
        String::from_utf8(bytes.clone())
            .unwrap()
            .contains("\"version\": 118")
    );
    let back = persistence::decode(&bytes).unwrap();
    assert_eq!(back.animation.locked, e.scene.animation.locked);
    assert_eq!(persistence::encode(&back).unwrap(), bytes);
    // A file that says it is older than locks can't hold them.
    let mut doc: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    doc["version"] = 117.into();
    let old = serde_json::to_vec(&doc).unwrap();
    assert!(persistence::decode(&old).is_err());
}

#[test]
fn remove_value_leaves_the_first_keys_value() {
    let (mut e, id) = one_item();
    ok(&mut e, "operandi.time.set frame:0");
    ok(
        &mut e,
        &format!("transform.channel name:pos.X value:1 item:{id}"),
    );
    ok(&mut e, &format!("operandi.key.set channels:{id}:pos.X"));
    ok(&mut e, "operandi.time.set frame:10");
    ok(
        &mut e,
        &format!("transform.channel name:pos.X value:2 item:{id}"),
    );
    ok(&mut e, &format!("operandi.key.set channels:{id}:pos.X"));
    assert_eq!(read(&e, id, "pos.X"), 2.);
    ok(
        &mut e,
        &format!("operandi.key.removeValue channels:{id}:pos.X"),
    );
    assert!(!e.scene.animation.is_animated(&ChannelKey::new(id, "pos.X")));
    assert_eq!(read(&e, id, "pos.X"), 1.);
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(read(&e, id, "pos.X"), 2.);
    // Nothing keyed: nothing to do, and no undo step.
    let steps = e.history.undo.len();
    ok(
        &mut e,
        &format!("operandi.key.removeValue channels:{id}:pos.Y"),
    );
    assert_eq!(e.history.undo.len(), steps);
}

#[test]
fn select_items_follows_the_links() {
    let (mut e, a) = one_item();
    e.dispatch(Command::NewMesh).unwrap();
    let b = e.scene.active().unwrap().id;
    ok(
        &mut e,
        &format!("operandi.rig.linkAdd driven:{a}:scl.Z driver:{b}:pos.X"),
    );
    ok(
        &mut e,
        &format!("operandi.channel.selectItems direction:input channels:{a}:scl.Z"),
    );
    assert_eq!(e.scene.selected_items(), vec![b]);
    ok(
        &mut e,
        &format!("operandi.channel.selectItems direction:output channels:{b}:pos.X"),
    );
    assert_eq!(e.scene.selected_items(), vec![a]);
    // Nothing drives pos.X on b; no selection change.
    assert!(
        line(
            &mut e,
            &format!("operandi.channel.selectItems direction:input channels:{b}:pos.X")
        )
        .is_err()
    );
    assert!(
        line(
            &mut e,
            &format!("operandi.channel.selectItems channels:{b}:pos.X")
        )
        .is_err()
    );
}

#[test]
fn paste_skips_incompatible_channels() {
    let (mut e, id) = one_item();
    ok(
        &mut e,
        &format!("transform.channel name:rot.X value:0.5 item:{id}"),
    );
    ok(
        &mut e,
        &format!("operandi.channel.copy channels:{id}:rot.X"),
    );
    // An angle onto a distance: nothing to paste.
    assert!(
        line(
            &mut e,
            &format!("operandi.channel.paste channels:{id}:pos.X")
        )
        .is_err()
    );
    assert_eq!(read(&e, id, "pos.X"), 0.);
    ok(
        &mut e,
        &format!("operandi.channel.paste channels:{id}:rot.Z"),
    );
    assert_eq!(read(&e, id, "rot.Z"), 0.5);
}
