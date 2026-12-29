//! Action layers: the measured cases T8 to T10 of the spec and its rules
//! AL-01..24. 24 fps, position X, default smooth keys.
use operandi_core::anim::actors::{Action, Layer};
use operandi_core::animation::{self, ChannelKey};
use operandi_core::*;

fn line(e: &mut Editor, text: &str) -> Result<Option<String>> {
    command_line::run_line(e, text).expect("a headless command line")
}

#[track_caller]
fn ok(e: &mut Editor, text: &str) {
    if let Err(err) = line(e, text) {
        panic!("{text}: {err}");
    }
}

fn x(e: &Editor, id: u64) -> f64 {
    e.scene.item(id).unwrap().transform.translation.x
}

fn set_x(e: &mut Editor, item: u64, value: f64) {
    let mut transform = e.scene.item(item).unwrap().transform.clone();
    transform.translation.x = value;
    e.dispatch(Command::ItemTransform { item, transform })
        .unwrap();
}

fn go(e: &mut Editor, frame: i64) {
    ok(e, &format!("operandi.time.set frame:{frame}"));
}

#[track_caller]
fn near(a: f64, b: f64) {
    assert!((a - b).abs() < 1e-6, "{a}, not {b}");
}

/// Position X of `id` at frames 0, 12 and 24.
#[track_caller]
fn plays(e: &mut Editor, id: u64, want: [f64; 3]) {
    let mut got = [0.; 3];
    for (value, frame) in got.iter_mut().zip([0, 12, 24]) {
        go(e, frame);
        *value = x(e, id);
    }
    for (a, b) in got.iter().zip(want) {
        assert!((a - b).abs() < 1e-6, "{got:?}, not {want:?}");
    }
}

fn key(id: u64) -> ChannelKey {
    ChannelKey::new(id, "pos.X")
}

/// `n` items at setup 7, keyed 2 at frame 0 and 4 at 24, moved into action
/// Walk of actor Hero. Frame 0.
fn walk(n: usize) -> (Editor, Vec<u64>) {
    let mut e = Editor::default();
    for _ in 0..n {
        e.scene.new_mesh().unwrap();
    }
    e.scene.selection.mode = Mode::Item;
    let ids: Vec<u64> = e.scene.items.iter().map(|i| i.id).collect();
    e.scene.select_item(Some(ids[0]));
    for &id in &ids {
        go(&mut e, 0);
        set_x(&mut e, id, 7.);
        ok(&mut e, &format!("operandi.key.set channels:{id}:pos.X"));
        set_x(&mut e, id, 2.);
        go(&mut e, 24);
        set_x(&mut e, id, 4.);
    }
    go(&mut e, 0);
    e.new_actor("Hero", &ids, &[]).unwrap();
    e.new_action("Walk", true).unwrap();
    (e, ids)
}

fn action(e: &Editor) -> &Action {
    e.scene.action_or_active(None).unwrap().1
}

fn layer(e: &Editor) -> &Layer {
    e.scene.layer_or_active(None).unwrap().2
}

fn new(e: &mut Editor, kind: &str) -> u64 {
    ok(e, &format!("operandi.actionLayer.new type:{kind}"));
    layer(e).id
}

/// A key at `frame` whose value to be seen is `value`.
fn key_at(e: &mut Editor, id: u64, frame: i64, value: f64) {
    go(e, frame);
    set_x(e, id, value);
    ok(e, &format!("operandi.key.set channels:{id}:pos.X"));
}

fn own_keys(e: &Editor, id: u64) -> Vec<f64> {
    let curve = &e.scene.animation.channels[&key(id)].curve;
    curve.keys.iter().map(|k| k.value).collect()
}

/// `e`'s scene saved and opened again.
fn reopened(e: &Editor) -> Scene {
    let bytes = persistence::encode(&e.scene).unwrap();
    let back = persistence::decode(&bytes).unwrap();
    assert_eq!(persistence::encode(&back).unwrap(), bytes);
    back
}

/// T8: typed 12 and 14 over 2 to 4; the layer holds the difference.
#[test]
fn t8_an_additive_layer_holds_the_difference() {
    let (mut e, ids) = walk(1);
    let id = ids[0];
    new(&mut e, "additive");
    assert_eq!(own_keys(&e, id), [0.; 0], "AL-13: none in an empty layer");
    plays(&mut e, id, [2., 3., 4.]);
    key_at(&mut e, id, 0, 12.);
    key_at(&mut e, id, 24, 14.);
    assert_eq!(own_keys(&e, id), [10., 10.]);
    plays(&mut e, id, [12., 13., 14.]);
    ok(&mut e, "operandi.actionLayer.mute on:true");
    plays(&mut e, id, [2., 3., 4.]);
    ok(&mut e, "operandi.actionLayer.mute");
    plays(&mut e, id, [12., 13., 14.]);
}

/// T9: with no mask, everything goes to setup until it is changed.
#[test]
fn t9_an_override_shows_setup_values() {
    let (mut e, ids) = walk(2);
    new(&mut e, "override");
    plays(&mut e, ids[0], [7., 7., 7.]);
    plays(&mut e, ids[1], [7., 7., 7.]);
    go(&mut e, 0);
    set_x(&mut e, ids[0], 9.);
    plays(&mut e, ids[0], [9., 9., 9.]);
    // AL-06: an additive layer adds to the override's result.
    new(&mut e, "additive");
    set_x(&mut e, ids[1], 17.);
    plays(&mut e, ids[1], [17., 17., 17.]);
    ok(&mut e, "operandi.actionLayer.enable on:false");
    plays(&mut e, ids[1], [2., 3., 4.]);
}

/// T10 and AL-05: only what is masked is replaced, and nothing else takes
/// edits in the layer.
#[test]
fn t10_a_mask_limits_an_override() {
    let (mut e, ids) = walk(2);
    new(&mut e, "override");
    ok(
        &mut e,
        &format!("operandi.actionLayer.mask items:{}", ids[1]),
    );
    plays(&mut e, ids[0], [2., 3., 4.]);
    plays(&mut e, ids[1], [7., 7., 7.]);
    go(&mut e, 0);
    let before = e.scene.clone();
    set_x(&mut e, ids[0], 50.);
    assert!(e.scene == before);
    assert!(e.anim.note.as_ref().unwrap().contains("mask"));
    ok(&mut e, "operandi.actionLayer.clearMask");
    plays(&mut e, ids[0], [7., 7., 7.]);
}

#[test]
fn al05_the_first_mask_keeps_or_clears_edits_outside_it() {
    for (how, kept) in [("keep", 9.), ("clear", 2.)] {
        let (mut e, ids) = walk(2);
        new(&mut e, "override");
        set_x(&mut e, ids[0], 9.);
        ok(
            &mut e,
            &format!("operandi.actionLayer.mask items:{} edited:{how}", ids[1]),
        );
        near(x(&e, ids[0]), kept);
    }
}

/// AL-03: the edit would vanish on the next time change, so it is refused.
#[test]
fn al03_a_channel_the_action_does_not_hold_is_refused() {
    let (mut e, ids) = walk(1);
    let y = |e: &Editor| e.scene.item(ids[0]).unwrap().transform.translation.y;
    for kind in ["additive", "override"] {
        new(&mut e, kind);
        let (before, steps) = (e.scene.clone(), e.history.undo.len());
        let mut transform = e.scene.item(ids[0]).unwrap().transform.clone();
        transform.translation.y = 5.;
        e.dispatch(Command::ItemTransform {
            item: ids[0],
            transform,
        })
        .unwrap();
        assert_eq!(y(&e), 0.);
        assert!(e.scene == before);
        assert_eq!(e.history.undo.len(), steps, "nothing to undo");
        let said = line(
            &mut e,
            &format!("operandi.key.set channels:{}:pos.Y", ids[0]),
        );
        assert!(said.unwrap_err().contains("Key this channel in the action"));
        assert!(e.scene == before);
    }
}

/// AL-08 and AL-15: the lower layer's share leaves room for the one above,
/// and each curve is eased on its own.
#[test]
fn al08_a_lower_layer_makes_room_for_the_ones_above() {
    let (mut e, ids) = walk(1);
    let id = ids[0];
    let low = new(&mut e, "additive");
    go(&mut e, 12);
    set_x(&mut e, id, 13.);
    new(&mut e, "additive");
    set_x(&mut e, id, 113.);
    ok(
        &mut e,
        &format!("operandi.actionLayer.activate layer:{low}"),
    );
    set_x(&mut e, id, 500.);
    near(x(&e, id), 500.);
    let held = &layer(&e).values[&key(id)];
    let held = serde_json::to_string(held).unwrap();
    assert!(held.contains("397"), "{held}");
    plays(&mut e, id, [499., 500., 501.]);
}

/// AL-17 [ours]: a value typed in an override stays with a layer above.
#[test]
fn al17_a_value_typed_under_another_layer_stays() {
    let (mut e, ids) = walk(1);
    let id = ids[0];
    let low = new(&mut e, "override");
    new(&mut e, "additive");
    set_x(&mut e, id, 75.);
    ok(
        &mut e,
        &format!("operandi.actionLayer.activate layer:{low}"),
    );
    set_x(&mut e, id, 5.);
    plays(&mut e, id, [5., 5., 5.]);
}

/// AL-14: with no keys in the layer an edit is one offset for all times;
/// after the first key, edits make keys. The action never changes.
#[test]
fn al14_the_layers_own_keys_decide() {
    let (mut e, ids) = walk(1);
    let id = ids[0];
    let action_was = action(&e).values.clone();
    new(&mut e, "additive");
    set_x(&mut e, id, 12.);
    assert!(own_keys(&e, id).is_empty());
    plays(&mut e, id, [12., 13., 14.]);
    go(&mut e, 0);
    ok(&mut e, &format!("operandi.key.set channels:{id}:pos.X"));
    go(&mut e, 24);
    set_x(&mut e, id, 24.);
    assert_eq!(own_keys(&e, id), [10., 20.]);
    assert_eq!(action(&e).values, action_was);
    // The last keys going leaves a value behind, as anywhere.
    ok(&mut e, &format!("operandi.key.remove channels:{id}:pos.X"));
    go(&mut e, 0);
    ok(&mut e, &format!("operandi.key.remove channels:{id}:pos.X"));
    plays(&mut e, id, [12., 13., 14.]);
}

/// AL-16: rotation adds per axis as plain numbers; scale adds too (AL-02).
#[test]
fn al16_rotation_and_scale_add() {
    let (mut e, ids) = walk(1);
    let id = ids[0];
    let put = |e: &mut Editor, name: &str, v: f64| {
        let key = ChannelKey::new(id, name);
        let mut t = e.scene.item(id).unwrap().transform.clone();
        let (group, axis) = key.transform_part().unwrap();
        match group {
            "rot" => t.rotation[axis] = v,
            _ => t.scale[axis] = v,
        }
        e.dispatch(Command::ItemTransform {
            item: id,
            transform: t,
        })
        .unwrap();
    };
    put(&mut e, "rot.X", 10.);
    put(&mut e, "scl.X", 2.);
    new(&mut e, "additive");
    put(&mut e, "rot.X", 40.);
    put(&mut e, "scl.X", 3.);
    ok(&mut e, "operandi.actionLayer.enable on:false");
    put(&mut e, "rot.X", 50.);
    put(&mut e, "scl.X", 5.);
    ok(&mut e, "operandi.actionLayer.enable on:true");
    let t = &e.scene.item(id).unwrap().transform;
    near(t.rotation.x, 80.);
    near(t.scale.x, 6.);
}

/// AL-09, AL-10: solo, lock, and a duplicate that moves nothing.
#[test]
fn al09_al10_solo_lock_and_duplicate() {
    let (mut e, ids) = walk(1);
    let id = ids[0];
    let low = new(&mut e, "additive");
    set_x(&mut e, id, 12.);
    let high = new(&mut e, "additive");
    set_x(&mut e, id, 112.);
    ok(&mut e, &format!("operandi.actionLayer.solo layer:{low}"));
    plays(&mut e, id, [12., 13., 14.]);
    go(&mut e, 0);
    // The active layer isn't heard: refused, with the reason.
    set_x(&mut e, id, 40.);
    near(x(&e, id), 12.);
    ok(&mut e, &format!("operandi.actionLayer.solo layer:{high}"));
    plays(&mut e, id, [102., 103., 104.]);
    ok(&mut e, "operandi.actionLayer.solo");
    ok(&mut e, "operandi.actionLayer.lock on:true");
    go(&mut e, 0);
    set_x(&mut e, id, 40.);
    near(x(&e, id), 112.);
    assert!(line(&mut e, "operandi.actionLayer.clear").is_err());
    ok(&mut e, "operandi.actionLayer.lock on:false");
    ok(&mut e, "operandi.actionLayer.duplicate");
    near(x(&e, id), 112.);
    let muted: Vec<bool> = action(&e).layers.iter().map(|l| l.muted).collect();
    assert_eq!(muted, [false, true, false]);
    assert_eq!(layer(&e).name, "Additive (2) (2)");
    ok(&mut e, "operandi.actionLayer.delete");
    assert_eq!(layer(&e).id, low, "the lowest is active then");
}

/// AL-12, AL-20: a key a frame over the scene range, playing the same.
#[test]
fn al12_bake_moves_the_result_into_the_action() {
    for kind in ["additive", "override"] {
        let (mut e, ids) = walk(2);
        new(&mut e, kind);
        key_at(&mut e, ids[0], 0, 12.);
        key_at(&mut e, ids[0], 24, 20.);
        go(&mut e, 12);
        let middle = x(&e, ids[0]);
        ok(
            &mut e,
            &format!("operandi.actionLayer.bake items:{}", ids[0]),
        );
        plays(&mut e, ids[0], [12., middle, 20.]);
        assert!(layer(&e).values.is_empty());
        ok(&mut e, "operandi.actionLayer.enable on:false");
        plays(&mut e, ids[0], [12., middle, 20.]);
        let time = &e.scene.time;
        let frames = time.rate.frame_at(time.end) - time.rate.frame_at(time.start) + 1;
        assert_eq!(own_keys(&e, ids[0]).len() as i64, frames);
        assert_eq!(own_keys(&e, ids[1]).len(), 2, "others stay");
    }
}

/// AL-22, AL-23: Interpolation is the action's own; an offset moves all.
#[test]
fn al22_al23_the_actions_settings_and_its_layers() {
    let (mut e, ids) = walk(1);
    let id = ids[0];
    new(&mut e, "additive");
    key_at(&mut e, id, 0, 12.);
    key_at(&mut e, id, 24, 24.);
    ok(&mut e, "operandi.action.interpolation type:stepped");
    plays(&mut e, id, [12., 17., 24.]);
    ok(&mut e, "operandi.action.interpolation type:curve");
    ok(&mut e, "operandi.action.offset frames:12");
    go(&mut e, 24);
    near(x(&e, id), 18.);
}

/// AL-24: Key Actor keys the layer at the value shown; Clear takes the
/// layers too.
#[test]
fn al24_key_actor_and_clear() {
    let (mut e, ids) = walk(2);
    new(&mut e, "additive");
    set_x(&mut e, ids[1], 12.);
    ok(&mut e, "operandi.actor.key");
    assert_eq!(own_keys(&e, ids[0]), [0.]);
    assert!(own_keys(&e, ids[1]).is_empty(), "plain in the layer");
    ok(&mut e, "operandi.action.clear");
    assert!(action(&e).layers.is_empty() && action(&e).values.is_empty());
    near(x(&e, ids[0]), 7.);
}

/// AL-18: copies of an item or an action have the layers' values too.
#[test]
fn al18_layers_are_copied() {
    let (mut e, ids) = walk(1);
    new(&mut e, "additive");
    set_x(&mut e, ids[0], 12.);
    ok(&mut e, "operandi.action.duplicate name:Run activate:true");
    plays(&mut e, ids[0], [12., 13., 14.]);
    set_x(&mut e, ids[0], 100.);
    let actions = &e.scene.animation.actors.list[0].actions;
    assert_ne!(actions[0].layers[0].id, actions[1].layers[0].id);
    assert_ne!(actions[0].layers[0].values, actions[1].layers[0].values);
    go(&mut e, 0);
    e.scene.select_item(Some(ids[0]));
    e.dispatch(Command::DuplicateItem).unwrap();
    let copy = e.scene.selected_items()[0];
    assert_ne!(copy, ids[0]);
    near(x(&e, copy), x(&e, ids[0]));
    assert!(layer(&e).values.contains_key(&key(copy)));
}

/// AL-19: every layer command is one undo step that goes back exactly, and
/// a saved scene plays the same.
#[test]
fn al19_undo_redo_and_reopen() {
    let (mut e, ids) = walk(2);
    new(&mut e, "additive");
    key_at(&mut e, ids[0], 0, 12.);
    key_at(&mut e, ids[0], 24, 14.);
    go(&mut e, 0);
    for text in [
        "operandi.actionLayer.new type:override name:Arms",
        "operandi.actionLayer.mask items:2",
        "operandi.actionLayer.clearMask",
        "operandi.actionLayer.rename name:Legs",
        "operandi.actionLayer.mute",
        "operandi.actionLayer.mute",
        "operandi.actionLayer.lock",
        "operandi.actionLayer.lock",
        "operandi.actionLayer.solo",
        "operandi.actionLayer.solo",
        "operandi.actionLayer.duplicate",
        "operandi.actionLayer.delete",
        "operandi.actionLayer.clear items:1",
        "operandi.actionLayer.bake items:1",
        "operandi.actionLayer.enable",
    ] {
        let text = text
            .replace("items:1", &format!("items:{}", ids[0]))
            .replace("items:2", &format!("items:{}", ids[1]));
        let (before, steps) = (e.scene.clone(), e.history.undo.len());
        ok(&mut e, &text);
        assert_eq!(e.history.undo.len(), steps + 1, "{text}");
        let after = e.scene.clone();
        e.dispatch(Command::Undo).unwrap();
        assert!(e.scene == before, "{text}");
        e.dispatch(Command::Redo).unwrap();
        assert!(e.scene == after, "{text}");
        assert_eq!(reopened(&e).animation, after.animation, "{text}");
    }
}

/// Setup mode edits the setup value, which an override shows.
#[test]
fn a_setup_edit_reaches_the_override() {
    let (mut e, ids) = walk(1);
    new(&mut e, "override");
    ok(&mut e, "operandi.anim.setup on:true");
    near(x(&e, ids[0]), 7.);
    set_x(&mut e, ids[0], 8.);
    ok(&mut e, "operandi.anim.setup on:false");
    plays(&mut e, ids[0], [8., 8., 8.]);
    assert!(layer(&e).values.is_empty());
}

/// Bake to Keys and the like put a new curve on the channel: in a layer it
/// becomes the layer's share.
#[test]
fn a_whole_new_curve_becomes_the_layers_share() {
    let (mut e, ids) = walk(1);
    let id = ids[0];
    new(&mut e, "additive");
    set_x(&mut e, id, 12.);
    e.bake_channels(&[key(id)]).unwrap();
    plays(&mut e, id, [12., 13., 14.]);
    assert!(own_keys(&e, id).iter().all(|v| (v - 10.).abs() < 1e-9));
    assert!(animation::pending(&e.scene).is_empty());
}

/// Files and presets without layers get what plays, not the layer's share.
#[test]
fn an_exported_curve_plays_the_whole_stack() {
    let (mut e, ids) = walk(1);
    let id = ids[0];
    new(&mut e, "additive");
    key_at(&mut e, id, 0, 5.);
    key_at(&mut e, id, 24, 9.);
    let time = e.scene.time;
    let live = &e.scene.animation.channels[&key(id)].curve;
    let flat = live.for_export(&time);
    assert!(flat.mix.is_none());
    for frame in [0, 7, 12, 24] {
        let t = time.rate.tick_of(frame);
        near(flat.value_at(t), live.value_at(t));
    }
}

/// AL-13: a script reads the layer's own keys, so writing them back
/// changes nothing.
#[test]
fn a_script_writes_the_keys_it_reads() {
    let (mut e, ids) = walk(1);
    let id = ids[0];
    new(&mut e, "additive");
    key_at(&mut e, id, 0, 5.);
    let data = operandi_core::animation::script_anim::anim_data(&e.scene, id).unwrap();
    let channels = serde_json::json!({ "channels": data["channels"] });
    e.set_anim_data(id, &channels).unwrap();
    assert_eq!(own_keys(&e, id), [3.]);
    go(&mut e, 0);
    near(x(&e, id), 5.);
}
