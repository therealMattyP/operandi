//! Driven actions: the measured cases T11, T12 and rules DA-01..17 of the
//! spec. 24 fps, position X.
use operandi_core::animation::ChannelKey;
use operandi_core::*;

#[track_caller]
fn ok(e: &mut Editor, text: &str) {
    if let Err(err) = command_line::run_line(e, text).expect("a headless command line") {
        panic!("{text}: {err}");
    }
}

fn refused(e: &mut Editor, text: &str) -> String {
    let result = command_line::run_line(e, text).expect("a headless command line");
    result.expect_err("should be refused")
}

fn go(e: &mut Editor, frame: i64) {
    ok(e, &format!("operandi.time.set frame:{frame}"));
}

fn x(e: &Editor) -> f64 {
    e.scene.items[0].transform.translation.x
}

fn set_x(e: &mut Editor, value: f64) {
    let item = e.scene.items[0].id;
    let mut transform = e.scene.items[0].transform.clone();
    transform.translation.x = value;
    e.dispatch(Command::ItemTransform { item, transform })
        .unwrap();
}

/// Position X at each `(frame, value)`.
#[track_caller]
fn plays(e: &mut Editor, want: &[(i64, f64)]) {
    for (frame, value) in want {
        go(e, *frame);
        assert!(
            (x(e) - value).abs() < 1e-6,
            "f{frame}: {}, not {value}",
            x(e)
        );
    }
}

/// An item at setup 7 in actor Hero, without actions.
fn hero() -> (Editor, ChannelKey) {
    let mut e = Editor::default();
    e.scene.new_mesh().unwrap();
    e.scene.selection.mode = Mode::Item;
    let id = e.scene.items[0].id;
    e.scene.select_item(Some(id));
    set_x(&mut e, 7.);
    e.new_actor("Hero", &[id], &[]).unwrap();
    (e, ChannelKey::new(id, "pos.X"))
}

/// A straight action keyed at two `(frame, value)`s. Returns its id.
fn action(e: &mut Editor, name: &str, keys: [(i64, f64); 2]) -> u64 {
    let id = e.new_action(name, false).unwrap();
    let item = e.scene.items[0].id;
    for (frame, value) in keys {
        go(e, frame);
        set_x(e, value);
        ok(e, &format!("operandi.key.set channels:{item}:pos.X"));
    }
    ok(e, "operandi.action.interpolation type:linear");
    id
}

/// Driven once from `frame` on.
fn drive(e: &mut Editor, action: u64, frame: i64, how: &str) {
    if !e.scene.animation.actors.is_driven(action) {
        ok(e, &format!("operandi.drivenAction.set action:{action}"));
    }
    go(e, frame);
    ok(e, &format!("operandi.drivenAction.{how} action:{action}"));
}

fn none(e: &mut Editor) {
    ok(e, "operandi.action.activate action:none");
}

fn undo(e: &mut Editor) {
    e.dispatch(Command::Undo).unwrap();
}

#[test]
fn t11_key_reverse_plays_it_backwards() {
    let (mut e, _) = hero();
    let walk = action(&mut e, "Walk", [(6, 10.), (18, 22.)]);
    ok(&mut e, "operandi.drivenAction.set");
    // DA-01, DA-14: nothing changes yet.
    plays(&mut e, &[(6, 10.), (18, 22.)]);
    drive(&mut e, walk, 24, "keyReverse");
    plays(
        &mut e,
        &[(24, 22.), (30, 16.), (36, 10.), (60, 10.), (0, 22.)],
    );
    // DA-03: also with (none).
    none(&mut e);
    plays(&mut e, &[(24, 22.), (30, 16.), (36, 10.)]);
}

#[test]
fn t12_the_higher_action_wins_an_overlap() {
    let (mut e, _) = hero();
    let a = action(&mut e, "A", [(0, 0.), (24, 24.)]);
    let b = action(&mut e, "B", [(0, 100.), (24, 124.)]);
    drive(&mut e, a, 24, "keyForward");
    drive(&mut e, b, 36, "keyForward");
    plays(&mut e, &[(36, 12.), (48, 24.), (49, 113.), (60, 124.)]);
    ok(&mut e, &format!("operandi.action.move action:{b} by:-1"));
    plays(&mut e, &[(35, 11.), (36, 100.), (48, 112.)]);
}

#[test]
fn da08_the_one_that_ran_last_holds() {
    let (mut e, _) = hero();
    let p = action(&mut e, "P", [(0, 10.), (12, 20.)]);
    let q = action(&mut e, "Q", [(0, 100.), (12, 200.)]);
    drive(&mut e, q, 48, "keyForward");
    drive(&mut e, p, 24, "keyForward");
    plays(
        &mut e,
        &[(0, 10.), (36, 20.), (47, 20.), (48, 100.), (90, 200.)],
    );
    // DA-09: with Q off, P keeps the channel.
    ok(
        &mut e,
        &format!("operandi.drivenAction.enable action:{q} on:false"),
    );
    plays(&mut e, &[(48, 20.), (90, 20.)]);
}

#[test]
fn da12_of_equal_ends_the_one_that_started_earlier_holds() {
    let (mut e, _) = hero();
    // Q is higher and plays until f36 too, but P started first.
    let q = action(&mut e, "Q", [(0, 100.), (12, 200.)]);
    let p = action(&mut e, "P", [(0, 10.), (18, 20.)]);
    drive(&mut e, p, 18, "keyForward");
    drive(&mut e, q, 24, "keyForward");
    plays(&mut e, &[(18, 10.), (24, 100.), (36, 200.), (37, 20.)]);
}

#[test]
fn da11_the_driver_added_first_plays_its_whole_range() {
    let (mut e, _) = hero();
    let walk = action(&mut e, "Walk", [(0, 0.), (12, 100.)]);
    drive(&mut e, walk, 24, "keyForward");
    drive(&mut e, walk, 30, "keyReverse");
    plays(&mut e, &[(30, 50.), (36, 100.), (39, 25.), (42, 0.)]);
    // DA-17.
    let names: Vec<String> = e
        .scene
        .animation
        .drivers(walk)
        .map(|k| k.channel.to_string())
        .collect();
    assert_eq!(names, ["Driver", "Driver1"]);
    // DA-10: one step takes the added driver back.
    undo(&mut e);
    assert_eq!(e.scene.animation.drivers(walk).count(), 1);
    plays(&mut e, &[(39, 100.)]);
}

#[test]
fn da03_its_channels_refuse_edits() {
    let (mut e, key) = hero();
    let walk = action(&mut e, "Walk", [(0, 0.), (12, 12.)]);
    let run = action(&mut e, "Run", [(0, 50.), (12, 50.)]);
    drive(&mut e, walk, 0, "keyForward");
    for active in [walk, run] {
        ok(&mut e, &format!("operandi.action.activate action:{active}"));
        go(&mut e, 6);
        let before = e.scene.clone();
        set_x(&mut e, 99.);
        assert_eq!(x(&e), 6.);
        assert_eq!(e.scene, before);
        assert!(
            refused(&mut e, &format!("operandi.key.set channels:{}", key.text()))
                .contains("driven action")
        );
        assert_eq!(e.scene, before);
    }
    // DA-06: off, the active action plays and takes edits.
    ok(&mut e, "operandi.drivenAction.disableAll on:true");
    plays(&mut e, &[(6, 50.)]);
    set_x(&mut e, 60.);
    plays(&mut e, &[(6, 60.)]);
    ok(&mut e, "operandi.drivenAction.disableAll on:false");
    plays(&mut e, &[(6, 6.)]);
}

/// DA-07: moving a driver's key by itself moves what it plays, and an undo
/// takes it back.
#[test]
fn a_driver_is_an_ordinary_channel() {
    let (mut e, _) = hero();
    let walk = action(&mut e, "Walk", [(0, 0.), (12, 12.)]);
    drive(&mut e, walk, 24, "keyForward");
    let driver = e.scene.animation.drivers(walk).next().unwrap();
    assert!(operandi_core::animation::keyable(
        &e.scene,
        driver.item,
        &driver.channel
    ));
    ok(&mut e, "operandi.drivenAction.selectDrivers");
    assert!(e.anim.selected_channels.contains(&driver));
    // Hold the action at its start from the last key on.
    go(&mut e, 36);
    let now = e.scene.time.current;
    e.add_key_at(&driver, now, Some(0.)).unwrap();
    assert_eq!(x(&e), 0.);
    undo(&mut e);
    assert_eq!(x(&e), 12.);
    e.dispatch(Command::Redo).unwrap();
    assert_eq!(x(&e), 0.);
}

#[test]
fn da14_da16_one_key_and_no_keys() {
    let (mut e, _) = hero();
    let id = e.new_action("Still", false).unwrap();
    go(&mut e, 0);
    set_x(&mut e, 3.);
    ok(&mut e, "operandi.drivenAction.set");
    assert!(refused(&mut e, "operandi.drivenAction.set").contains("already"));
    drive(&mut e, id, 12, "keyForward");
    let driver = e.scene.animation.drivers(id).next().unwrap();
    let span = e.scene.animation.channels[&driver]
        .curve
        .key_span()
        .unwrap();
    let rate = e.scene.time.rate;
    assert_eq!(span, (rate.tick_of(12), rate.tick_of(36)));
    none(&mut e);
    plays(&mut e, &[(0, 3.), (24, 3.)]);
}

/// DA-13, DA-14: one key plays nothing, and a keyed driver is left alone.
#[test]
fn a_driver_keyed_by_hand_is_left_alone() {
    let (mut e, _) = hero();
    let walk = action(&mut e, "Walk", [(0, 0.), (12, 12.)]);
    none(&mut e);
    ok(&mut e, &format!("operandi.drivenAction.set action:{walk}"));
    let driver = e.scene.animation.drivers(walk).next().unwrap();
    e.add_key_at(&driver, e.scene.time.rate.tick_of(3), Some(0.5))
        .unwrap();
    plays(&mut e, &[(0, 7.), (3, 7.), (24, 7.)]);
    drive(&mut e, walk, 24, "keyForward");
    assert_eq!(e.scene.animation.drivers(walk).count(), 2);
    assert_eq!(e.scene.animation.channels[&driver].curve.keys.len(), 1);
    plays(&mut e, &[(3, 0.), (30, 6.), (36, 12.)]);
}

/// DA-15: the layers play at the action's own moment.
#[test]
fn da15_layers_come_along() {
    let (mut e, _) = hero();
    let walk = action(&mut e, "Walk", [(6, 0.), (18, 12.)]);
    ok(&mut e, "operandi.actionLayer.new type:additive");
    go(&mut e, 6);
    set_x(&mut e, 100.);
    drive(&mut e, walk, 24, "keyForward");
    plays(&mut e, &[(24, 100.), (30, 106.), (36, 112.)]);
}

#[test]
fn removing_copying_and_reopening() {
    let (mut e, _) = hero();
    let walk = action(&mut e, "Walk", [(0, 0.), (12, 12.)]);
    none(&mut e);
    drive(&mut e, walk, 24, "keyForward");
    go(&mut e, 30);
    let bytes = persistence::encode(&e.scene).unwrap();
    let back = persistence::decode(&bytes).unwrap();
    assert_eq!(persistence::encode(&back).unwrap(), bytes);
    assert_eq!(back.items[0].transform.translation.x, 6.);
    let driven = e.scene.clone();
    ok(
        &mut e,
        &format!("operandi.drivenAction.remove action:{walk}"),
    );
    assert_eq!(x(&e), 7.);
    assert_eq!(e.scene.animation.rig.user, []);
    // DA-10: the driver, its keys and the switch come back.
    undo(&mut e);
    assert_eq!(e.scene.animation, driven.animation);
    assert_eq!(x(&e), 6.);
    // AA-29: a copy has drivers of its own.
    let copy = e.duplicate_action(walk, "Copy", false).unwrap();
    ok(&mut e, &format!("operandi.action.delete action:{walk}"));
    assert_eq!(e.scene.animation.rig.user.len(), 1);
    assert_eq!(x(&e), 6.);
    ok(&mut e, &format!("operandi.action.delete action:{copy}"));
    assert_eq!(x(&e), 7.);
    assert!(e.scene.animation.rig.user.is_empty());
}
