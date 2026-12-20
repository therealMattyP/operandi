//! Haul column assignments (Channel Haul, CHL-181..184): assign, clear,
//! undo, save and reopen (native version 121 only when there are any),
//! clean-up on item and user channel delete, rename and duplicate, and the
//! channels Channel Haul would haul now.
use operandi_core::animation::ChannelKey;
use operandi_core::haul::{Axis, Button, Slot};
use operandi_core::*;
use std::collections::BTreeSet;

fn line(e: &mut Editor, text: &str) -> Result<Option<String>> {
    command_line::run_line(e, text).expect("a headless command line")
}
fn ok(e: &mut Editor, text: &str) {
    line(e, text).unwrap_or_else(|err| panic!("{text}: {err}"));
}
fn two_items() -> (Editor, u64, u64) {
    let mut e = Editor::default();
    e.dispatch(Command::NewMesh).unwrap();
    let a = e.scene.active().unwrap().id;
    e.dispatch(Command::NewMesh).unwrap();
    let b = e.scene.active().unwrap().id;
    (e, a, b)
}
fn key(item: u64, name: &str) -> ChannelKey {
    ChannelKey::new(item, name)
}
const MIDDLE_UP: Slot = Slot {
    button: Button::Middle,
    axis: Axis::Up,
};

#[test]
fn assign_and_clear_are_one_undo_step_each() {
    let (mut e, a, b) = two_items();
    ok(
        &mut e,
        &format!("operandi.channel.haulAssign channels:{a}:pos.X,{b}:rot.Y button:middle axis:up"),
    );
    assert_eq!(e.scene.animation.hauls.len(), 2);
    assert_eq!(e.scene.haul_slot(&key(a, "pos.X")), MIDDLE_UP);
    assert_eq!(e.scene.haul_slot(&key(a, "pos.Y")), Slot::IMPLICIT);
    e.dispatch(Command::Undo).unwrap();
    assert!(e.scene.animation.hauls.is_empty());
    e.dispatch(Command::Redo).unwrap();
    assert_eq!(e.scene.animation.hauls.len(), 2);
    ok(
        &mut e,
        &format!("operandi.channel.haulClear channels:{a}:pos.X"),
    );
    assert_eq!(e.scene.animation.hauls.len(), 1);
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(e.scene.animation.hauls.len(), 2);
}

#[test]
fn clearing_items_clears_every_channel_on_them() {
    let (mut e, a, b) = two_items();
    ok(
        &mut e,
        &format!(
            "operandi.channel.haulAssign channels:{a}:pos.X,{a}:pos.Y,{b}:rot.Y button:right axis:sideways"
        ),
    );
    ok(&mut e, &format!("operandi.channel.haulClear items:{a}"));
    let left: Vec<_> = e.scene.animation.hauls.keys().cloned().collect();
    assert_eq!(left, vec![key(b, "rot.Y")]);
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(e.scene.animation.hauls.len(), 3);
}

#[test]
fn no_change_makes_no_step_and_bad_input_is_refused() {
    let (mut e, a, _) = two_items();
    let cmd = format!("operandi.channel.haulAssign channels:{a}:pos.X button:left axis:up");
    ok(&mut e, &cmd);
    let steps = e.history.undo.len();
    ok(&mut e, &cmd);
    ok(
        &mut e,
        &format!("operandi.channel.haulClear items:{}", a + 99),
    );
    assert_eq!(e.history.undo.len(), steps);
    let before = e.scene.clone();
    for bad in [
        format!("operandi.channel.haulAssign channels:{a}:nope button:left axis:up"),
        format!("operandi.channel.haulAssign channels:{a}:pos.X button:fourth axis:up"),
        format!("operandi.channel.haulAssign channels:{a}:pos.X button:left axis:diagonal"),
        "operandi.channel.haulClear".to_string(),
    ] {
        assert!(line(&mut e, &bad).is_err(), "{bad}");
    }
    assert_eq!(e.scene, before);
}

#[test]
fn assignments_save_as_version_120_only_when_present() {
    let (mut e, a, _) = two_items();
    let plain = String::from_utf8(persistence::encode(&e.scene).unwrap()).unwrap();
    assert!(!plain.contains("\"version\": 121"), "no hauls, old version");
    ok(
        &mut e,
        &format!("operandi.channel.haulAssign channels:{a}:rot.Y button:middle axis:up"),
    );
    let bytes = persistence::encode(&e.scene).unwrap();
    assert!(
        String::from_utf8(bytes.clone())
            .unwrap()
            .contains("\"version\": 121")
    );
    let back = persistence::decode(&bytes).unwrap();
    assert_eq!(back.animation.hauls, e.scene.animation.hauls);
    assert_eq!(persistence::encode(&back).unwrap(), bytes);
    // A file that says it is older than assignments can't hold them.
    let mut doc: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    doc["version"] = 119.into();
    assert!(persistence::decode(&serde_json::to_vec(&doc).unwrap()).is_err());
    // Clearing goes back to the older version.
    ok(&mut e, &format!("operandi.channel.haulClear items:{a}"));
    let cleared = String::from_utf8(persistence::encode(&e.scene).unwrap()).unwrap();
    assert!(!cleared.contains("\"version\": 121"));
}

#[test]
fn deleting_an_item_drops_its_assignments() {
    let (mut e, a, b) = two_items();
    ok(
        &mut e,
        &format!("operandi.channel.haulAssign channels:{a}:pos.X,{b}:pos.X button:right axis:up"),
    );
    e.dispatch(Command::DeleteItem).unwrap();
    let left: Vec<_> = e.scene.animation.hauls.keys().cloned().collect();
    assert_eq!(left, vec![key(a, "pos.X")]);
}

#[test]
fn a_recreated_user_channel_starts_clean() {
    let (mut e, a, _) = two_items();
    ok(
        &mut e,
        &format!("operandi.rig.userChannelAdd item:{a} name:crank type:angle"),
    );
    ok(
        &mut e,
        &format!("operandi.channel.haulAssign channels:{a}:crank button:middle axis:up"),
    );
    ok(
        &mut e,
        &format!("operandi.rig.userChannelRemove item:{a} name:crank"),
    );
    assert!(e.scene.animation.hauls.is_empty());
    ok(
        &mut e,
        &format!("operandi.rig.userChannelAdd item:{a} name:crank type:angle"),
    );
    assert_eq!(e.scene.haul_slot(&key(a, "crank")), Slot::IMPLICIT);
    assert!(e.scene.animation.hauls.is_empty());
}

#[test]
fn renaming_a_user_channel_carries_its_assignment() {
    let (mut e, a, _) = two_items();
    ok(
        &mut e,
        &format!("operandi.rig.userChannelAdd item:{a} name:crank type:angle"),
    );
    ok(
        &mut e,
        &format!("operandi.channel.haulAssign channels:{a}:crank button:right axis:up"),
    );
    ok(
        &mut e,
        &format!("operandi.rig.userChannelEdit item:{a} name:crank rename:spin"),
    );
    let left: Vec<_> = e.scene.animation.hauls.iter().collect();
    assert_eq!(
        left,
        vec![(
            &key(a, "spin"),
            &Slot {
                button: Button::Right,
                axis: Axis::Up
            }
        )]
    );
}

#[test]
fn duplicate_copies_the_assignments() {
    let (mut e, a, _) = two_items();
    ok(
        &mut e,
        &format!("operandi.channel.haulAssign channels:{a}:pos.X button:middle axis:up"),
    );
    e.scene.select_item(Some(a));
    e.dispatch(Command::DuplicateItem).unwrap();
    let copy = e.scene.active().unwrap().id;
    assert_ne!(copy, a);
    assert_eq!(e.scene.haul_slot(&key(copy, "pos.X")), MIDDLE_UP);
    assert_eq!(e.scene.haul_slot(&key(a, "pos.X")), MIDDLE_UP);
}

#[test]
fn targets_are_explicit_on_selected_items_plus_selected_channels() {
    let (mut e, a, b) = two_items();
    ok(
        &mut e,
        &format!("operandi.channel.haulAssign channels:{a}:pos.X,{b}:pos.X button:middle axis:up"),
    );
    let selected: BTreeSet<ChannelKey> = [key(a, "pos.X"), key(a, "pos.Y")].into();
    let got = haul_assign::haul_targets(&e.scene, &selected, &[a]);
    assert_eq!(
        got,
        vec![
            (key(a, "pos.X"), MIDDLE_UP),
            (key(a, "pos.Y"), Slot::IMPLICIT)
        ]
    );
    // Nothing selected, item b selected: only its explicit assignment.
    let got = haul_assign::haul_targets(&e.scene, &BTreeSet::new(), &[b]);
    assert_eq!(got, vec![(key(b, "pos.X"), MIDDLE_UP)]);
    assert!(haul_assign::haul_targets(&e.scene, &BTreeSet::new(), &[]).is_empty());
}

#[test]
fn the_tool_slot_is_exclusive_droppable_and_settled_for_backups() {
    let (mut e, _, _) = two_items();
    assert!(e.backup_ready());
    e.dispatch(Command::ArmChannelHaul).unwrap();
    assert_eq!(e.session.active_task(), Some(ActiveTask::ChannelHaul));
    assert_eq!(e.session.open_task_slots(), 1);
    // An open Channel Haul with no drag is settled: auto-save may back up.
    assert!(e.backup_ready());
    // Its own command toggles it off.
    e.dispatch(Command::ArmChannelHaul).unwrap();
    assert!(e.session.active_task().is_none());
    // Another tool replaces it; Drop and Cancel close it.
    e.dispatch(Command::ArmChannelHaul).unwrap();
    e.dispatch(Command::Activate(Tool::Box)).unwrap();
    assert!(e.session.channel_haul.is_none());
    assert!(e.session.open_task_slots() <= 1);
    e.dispatch(Command::ArmChannelHaul).unwrap();
    e.dispatch(Command::Drop).unwrap();
    assert!(e.session.channel_haul.is_none());
    e.dispatch(Command::ArmChannelHaul).unwrap();
    e.dispatch(Command::Cancel).unwrap();
    assert!(e.session.channel_haul.is_none());
}
