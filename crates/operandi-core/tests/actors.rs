//! Actors and actions: the measured cases T1 to T6 of the spec and its
//! rules AA-01..36, and poses (T7, PO-01..10). 24 fps, position X, default smooth keys.
use operandi_core::animation::{self, AutoKey, ChannelKey};
use operandi_core::*;

fn line(e: &mut Editor, text: &str) -> Result<Option<String>> {
    command_line::run_line(e, text).expect("a headless command line")
}

fn ok(e: &mut Editor, text: &str) {
    if let Err(err) = line(e, text) {
        panic!("{text}: {err}");
    }
}

/// A scene of `n` mesh items in Items mode, the first selected; their ids.
fn items(n: usize) -> (Editor, Vec<u64>) {
    let mut e = Editor::default();
    for _ in 0..n {
        e.scene.new_mesh().unwrap();
    }
    e.scene.selection.mode = Mode::Item;
    let ids: Vec<u64> = e.scene.items.iter().map(|i| i.id).collect();
    e.scene.select_item(Some(ids[0]));
    (e, ids)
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

/// Keys position X of `id`: `a` at frame 0 and `b` at 24, over setup
/// `setup`.
fn key_x(e: &mut Editor, id: u64, setup: f64, [a, b]: [f64; 2]) {
    go(e, 0);
    set_x(e, id, setup);
    ok(e, &format!("operandi.key.set channels:{id}:pos.X"));
    set_x(e, id, a);
    go(e, 24);
    set_x(e, id, b);
    go(e, 0);
}

/// Actor `name` of `ids`, made the current one; its id.
fn actor(e: &mut Editor, name: &str, ids: &[u64]) -> u64 {
    e.new_actor(name, ids, &[]).unwrap()
}

fn action(e: &mut Editor, name: &str) -> u64 {
    e.new_action(name, false).unwrap()
}

fn activate(e: &mut Editor, id: u64) {
    ok(e, &format!("operandi.action.activate action:{id}"));
}

fn none(e: &mut Editor) {
    ok(e, "operandi.action.activate action:none");
}

/// T1: setup 7, keys 2 to 4, moved into action Walk; the item, the action.
fn walk() -> (Editor, u64, u64) {
    let (mut e, ids) = items(1);
    key_x(&mut e, ids[0], 7., [2., 4.]);
    actor(&mut e, "Hero", &ids);
    let id = e.new_action("Walk", true).unwrap();
    (e, ids[0], id)
}

fn reopened(e: &Editor) -> Scene {
    let bytes = persistence::encode(&e.scene).unwrap();
    let back = persistence::decode(&bytes).unwrap();
    assert_eq!(persistence::encode(&back).unwrap(), bytes);
    back
}

fn values(e: &Editor, action: u64) -> usize {
    let actors = &e.scene.animation.actors;
    actors.find_action(action).unwrap().1.values.len()
}

#[test]
fn t1_t2_transfer_moves_the_scene_keys() {
    let (mut e, id, action) = walk();
    plays(&mut e, id, [2., 3., 4.]);
    none(&mut e);
    plays(&mut e, id, [7., 7., 7.]);
    activate(&mut e, action);
    plays(&mut e, id, [2., 3., 4.]);
}

#[test]
fn t3_the_first_edit_copies_the_scene_curve() {
    let (mut e, ids) = items(1);
    key_x(&mut e, ids[0], 0., [0., 4.]);
    actor(&mut e, "Hero", &ids);
    let action = action(&mut e, "Walk");
    // AA-22: empty, so the scene shows through.
    plays(&mut e, ids[0], [0., 2., 4.]);
    go(&mut e, 12);
    set_x(&mut e, ids[0], 10.);
    plays(&mut e, ids[0], [0., 10., 4.]);
    none(&mut e);
    plays(&mut e, ids[0], [0., 2., 4.]);
    // AA-25: a scene edit doesn't show where the action has its own.
    go(&mut e, 12);
    set_x(&mut e, ids[0], 1.);
    activate(&mut e, action);
    plays(&mut e, ids[0], [0., 10., 4.]);
}

#[test]
fn t4_a_plain_value_belongs_to_its_action() {
    let (mut e, ids) = items(1);
    set_x(&mut e, ids[0], 3.);
    actor(&mut e, "Hero", &ids);
    let walk = action(&mut e, "Walk");
    let run = action(&mut e, "Run");
    set_x(&mut e, ids[0], 30.);
    plays(&mut e, ids[0], [30.; 3]);
    activate(&mut e, walk);
    plays(&mut e, ids[0], [3.; 3]);
    none(&mut e);
    plays(&mut e, ids[0], [3.; 3]);
    activate(&mut e, run);
    near(x(&e, ids[0]), 30.);
    let back = reopened(&e);
    near(back.items[0].transform.translation.x, 30.);
}

#[test]
fn t5_the_actor_made_first_wins() {
    let (mut e, ids) = items(1);
    let a = actor(&mut e, "A", &ids);
    let in_a = action(&mut e, "One");
    set_x(&mut e, ids[0], 10.);
    let b = actor(&mut e, "B", &ids);
    ok(
        &mut e,
        &format!("operandi.action.activate actor:{a} action:none"),
    );
    let in_b = action(&mut e, "Two");
    set_x(&mut e, ids[0], 20.);
    activate(&mut e, in_a);
    near(x(&e, ids[0]), 10.);
    // AA-09: the edit goes where the showing value is, though B is current.
    assert_eq!(e.scene.animation.actors.current, Some(b));
    set_x(&mut e, ids[0], 11.);
    ok(
        &mut e,
        &format!("operandi.action.activate actor:{a} action:none"),
    );
    near(x(&e, ids[0]), 20.);
    activate(&mut e, in_a);
    near(x(&e, ids[0]), 11.);
    assert_eq!((values(&e, in_a), values(&e, in_b)), (1, 1));
}

#[test]
fn t6_leaving_the_actor_deletes_the_values() {
    let (mut e, id, action) = walk();
    ok(&mut e, &format!("operandi.actor.remove items:{id}"));
    assert_eq!(values(&e, action), 0);
    ok(&mut e, &format!("operandi.actor.add items:{id}"));
    plays(&mut e, id, [7.; 3]);
    // AA-07: deleting the actor keeps the item.
    ok(&mut e, "operandi.actor.delete");
    assert!(e.scene.animation.actors.list.is_empty());
    near(x(&e, id), 7.);
}

#[test]
fn aa08_channel_actor_takes_only_its_channels() {
    let (mut e, ids) = items(1);
    ok(
        &mut e,
        &format!(
            "operandi.actor.new name:Hero from:channels channels:{}:pos.X",
            ids[0]
        ),
    );
    let action = action(&mut e, "Walk");
    let mut transform = e.scene.items[0].transform.clone();
    transform.translation.x = 5.;
    transform.translation.y = 6.;
    let item = ids[0];
    e.dispatch(Command::ItemTransform { item, transform })
        .unwrap();
    assert_eq!(values(&e, action), 1);
    none(&mut e);
    near(x(&e, item), 0.);
    near(e.scene.items[0].transform.translation.y, 6.);
}

#[test]
fn aa12_an_edit_goes_to_the_items_own_actor() {
    let (mut e, ids) = items(2);
    let b = actor(&mut e, "B", &ids[1..]);
    let in_b = action(&mut e, "Two");
    let a = actor(&mut e, "A", &ids[..1]);
    action(&mut e, "One");
    assert_eq!(e.scene.animation.actors.current, Some(a));
    set_x(&mut e, ids[1], 50.);
    assert_eq!(values(&e, in_b), 1);
    ok(
        &mut e,
        &format!("operandi.action.activate actor:{b} action:none"),
    );
    set_x(&mut e, ids[1], 60.);
    activate(&mut e, in_b);
    near(x(&e, ids[1]), 50.);
}

#[test]
fn aa04_aa10_the_item_selected_last_picks_the_actor() {
    let (mut e, ids) = items(4);
    let a = actor(&mut e, "A", &ids[..2]);
    let b = actor(&mut e, "B", &ids[1..3]);
    let current = |e: &Editor| e.scene.animation.actors.current;
    let pick = |e: &mut Editor, id| e.dispatch(Command::SelectItems(vec![id])).unwrap();
    pick(&mut e, ids[0]);
    pick(&mut e, ids[2]);
    assert_eq!(current(&e), Some(b));
    // In no actor: B stays. In both: B stays too, it is the current one.
    pick(&mut e, ids[3]);
    pick(&mut e, ids[1]);
    assert_eq!(current(&e), Some(b));
    pick(&mut e, ids[0]);
    assert_eq!(current(&e), Some(a));
    // Of several, the one picked last (the primary item).
    e.dispatch(Command::SelectItems(vec![ids[2], ids[0]]))
        .unwrap();
    assert_eq!(current(&e), Some(b));
}

#[test]
fn aa11_key_actor_keys_what_is_animated() {
    let (mut e, ids) = items(2);
    key_x(&mut e, ids[1], 0., [0., 4.]);
    e.dispatch(Command::SelectItems(vec![ids[0]])).unwrap();
    actor(&mut e, "Hero", &ids);
    go(&mut e, 12);
    ok(&mut e, "operandi.actor.key");
    let channels = &e.scene.animation.channels;
    assert_eq!(channels.len(), 1);
    let keyed = &channels[&ChannelKey::new(ids[1], "pos.X")].curve;
    assert_eq!(keyed.keys.len(), 3);
}

#[test]
fn aa26_switching_keys_the_edit() {
    let (mut e, id, action) = walk();
    e.scene.animation.settings.auto_key = AutoKey::Off;
    go(&mut e, 12);
    set_x(&mut e, id, 9.);
    let steps = e.history.undo.len();
    none(&mut e);
    assert_eq!(e.history.undo.len(), steps + 1);
    near(x(&e, id), 7.);
    // AA-36: undoing the switch shows the action with the edit.
    e.dispatch(Command::Undo).unwrap();
    near(x(&e, id), 9.);
    e.dispatch(Command::Redo).unwrap();
    go(&mut e, 6);
    activate(&mut e, action);
    plays(&mut e, id, [2., 9., 4.]);
}

#[test]
fn aa26_leaving_none_keys_the_edit_at_scene_level() {
    let (mut e, ids) = items(1);
    key_x(&mut e, ids[0], 0., [0., 4.]);
    actor(&mut e, "Hero", &ids);
    let walk = action(&mut e, "Walk");
    none(&mut e);
    e.scene.animation.settings.auto_key = AutoKey::Off;
    go(&mut e, 12);
    set_x(&mut e, ids[0], 9.);
    activate(&mut e, walk);
    assert_eq!(values(&e, walk), 0);
    none(&mut e);
    plays(&mut e, ids[0], [0., 9., 4.]);
}

#[test]
fn aa28_setup_mode_shows_and_edits_setup() {
    let (mut e, id, action) = walk();
    let run = e.new_action("Run", false).unwrap();
    activate(&mut e, action);
    ok(&mut e, "operandi.anim.setup on:true");
    near(x(&e, id), 7.);
    set_x(&mut e, id, 8.);
    ok(&mut e, "operandi.anim.setup on:false");
    plays(&mut e, id, [2., 3., 4.]);
    activate(&mut e, run);
    near(x(&e, id), 8.);
    set_x(&mut e, id, 1.);
    ok(&mut e, "operandi.anim.setup on:true");
    near(x(&e, id), 8.);
    ok(&mut e, "operandi.anim.setup on:false");
    near(x(&e, id), 1.);
}

#[test]
fn aa29_duplicate_clear_and_delete() {
    let (mut e, id, action) = walk();
    ok(&mut e, "operandi.action.interpolation type:stepped");
    ok(&mut e, "operandi.action.duplicate activate:true");
    let actors = &e.scene.animation.actors;
    let copy = actors.current_actor().unwrap().active_action().unwrap();
    assert_eq!(copy.name, "Walk (2)");
    assert_eq!(copy.interpolation, anim_curve::PlayAs::Stepped);
    let copy = copy.id;
    set_x(&mut e, id, 99.);
    activate(&mut e, action);
    plays(&mut e, id, [2., 2., 4.]);
    ok(&mut e, &format!("operandi.action.clear action:{action}"));
    assert_eq!(values(&e, action), 0);
    plays(&mut e, id, [7.; 3]);
    activate(&mut e, copy);
    ok(&mut e, "operandi.action.delete");
    let hero = e.scene.animation.actors.current_actor().unwrap();
    assert_eq!((hero.active, hero.actions.len()), (None, 1));
    near(x(&e, id), 7.);
}

/// AA-34's numbers: keys 2, 10, 4; frame 3 is 4 Linear, 2 Stepped, 3.25
/// Curve, whichever way the middle key was made.
#[test]
fn aa29_aa34_interpolation_leaves_the_keys_alone() {
    for made_in in ["curve", "linear", "stepped"] {
        let (mut e, id, _) = walk();
        ok(
            &mut e,
            &format!("operandi.action.interpolation type:{made_in}"),
        );
        go(&mut e, 12);
        set_x(&mut e, id, 10.);
        for (how, want) in [("linear", 4.), ("stepped", 2.), ("curve", 3.25)] {
            ok(&mut e, &format!("operandi.action.interpolation type:{how}"));
            go(&mut e, 3);
            near(x(&e, id), want);
        }
    }
}

#[test]
fn aa30_auto_fit_sets_the_range() {
    let (mut e, _, action) = walk();
    none(&mut e);
    let before = animation::current_range(&e.scene);
    activate(&mut e, action);
    assert_eq!(animation::current_range(&e.scene), before);
    ok(&mut e, "operandi.action.autoFit on:true");
    none(&mut e);
    activate(&mut e, action);
    let rate = e.scene.time.rate;
    let fitted = animation::current_range(&e.scene);
    assert_eq!(fitted, (rate.tick_of(0), rate.tick_of(24)));
}

#[test]
fn aa31_offset_moves_every_key() {
    let (mut e, id, _) = walk();
    ok(&mut e, "operandi.action.offset frames:12");
    plays(&mut e, id, [2., 2., 3.]);
}

#[test]
fn aa33_removing_the_animation_keeps_a_value_in_the_action() {
    let (mut e, ids) = items(1);
    let id = ids[0];
    key_x(&mut e, id, 0., [0., 4.]);
    actor(&mut e, "Hero", &ids);
    let walk = action(&mut e, "Walk");
    go(&mut e, 12);
    set_x(&mut e, id, 10.);
    ok(
        &mut e,
        &format!("operandi.key.removeAnimation channels:{id}:pos.X"),
    );
    plays(&mut e, id, [10.; 3]);
    assert_eq!(values(&e, walk), 1);
    // [ours] Reset empties the action only: the scene level shows again.
    ok(&mut e, &format!("operandi.key.reset channels:{id}:pos.X"));
    assert_eq!(values(&e, walk), 0);
    plays(&mut e, id, [0., 2., 4.]);
}

#[test]
fn aa35_transfer_leaves_another_actors_action_alone() {
    let (mut e, id, walk) = walk();
    actor(&mut e, "Other", &[id]);
    let new = e.new_action("Mine", true).unwrap();
    assert_eq!((values(&e, walk), values(&e, new)), (1, 0));
    plays(&mut e, id, [2., 3., 4.]);
}

#[test]
fn aa13_a_duplicate_joins_with_its_own_values() {
    for how in [Command::DuplicateItem, Command::DuplicateHierarchy] {
        let (mut e, id, action) = walk();
        let run = e.new_action("Run", false).unwrap();
        set_x(&mut e, id, 30.);
        e.dispatch(how).unwrap();
        let copy = e.scene.selection.item.unwrap();
        assert_ne!(copy, id);
        near(x(&e, copy), 30.);
        assert_eq!((values(&e, action), values(&e, run)), (2, 2));
        set_x(&mut e, copy, 31.);
        near(x(&e, id), 30.);
        activate(&mut e, action);
        plays(&mut e, copy, [2., 3., 4.]);
        none(&mut e);
        near(x(&e, copy), 7.);
    }
}

#[test]
fn aa32_import_matches_by_place_in_the_tree() {
    let (mut e, ids) = items(6);
    for (child, parent) in [(1, 0), (2, 0), (4, 3), (5, 3)] {
        e.scene
            .set_parents(&[ids[child]], Some(ids[parent]), true)
            .unwrap();
    }
    actor(&mut e, "Left", &ids[..3]);
    let walk = action(&mut e, "Walk");
    set_x(&mut e, ids[1], 1.);
    set_x(&mut e, ids[2], 2.);
    // One child isn't a member: it still counts, but gets nothing.
    actor(&mut e, "Right", &ids[3..5]);
    ok(&mut e, &format!("operandi.action.import from:{walk}"));
    near(x(&e, ids[4]), 1.);
    near(x(&e, ids[5]), 0.);
    let before = e.scene.clone();
    e.scene.set_parents(&[ids[5]], None, true).unwrap();
    let err = line(&mut e, &format!("operandi.action.import from:{walk}")).unwrap_err();
    assert!(err.contains("differ"), "{err}");
    assert_eq!(before.animation, e.scene.animation);
}

#[test]
fn aa36_every_command_is_one_undo_step() {
    let (mut e, id, walk) = walk();
    // At 0 the pose holds 2, so at 12 setting and updating change something.
    pose(&mut e, "Rest", "channels:animated");
    e.scene.new_mesh().unwrap();
    let other = e.scene.items.last().unwrap().id;
    for text in [
        "operandi.actor.new name:B from:empty".to_owned(),
        "operandi.actor.current actor:none".into(),
        "operandi.actor.rename actor:HERO name:Villain".into(),
        format!("operandi.actor.add actor:HERO items:{other}"),
        format!("operandi.actor.remove actor:HERO items:{id}"),
        "operandi.actor.delete actor:HERO".into(),
        "operandi.actor.key".into(),
        "operandi.action.new name:Run transfer:true".into(),
        "operandi.action.activate action:none".into(),
        format!("operandi.action.rename action:{walk} name:Run"),
        "operandi.action.duplicate activate:true".into(),
        "operandi.action.clear".into(),
        "operandi.action.delete".into(),
        "operandi.action.interpolation type:linear".into(),
        "operandi.action.offset frames:3".into(),
        "operandi.actorPose.store name:Wave".into(),
        "operandi.actorPose.activate pose:none".into(),
        "operandi.actorPose.set".into(),
        "operandi.actorPose.update".into(),
        format!("operandi.actorPose.remove items:{id}"),
        format!("operandi.actorPose.add items:{id} channels:all"),
        "operandi.actorPose.rename name:Wave".into(),
        "operandi.actorPose.duplicate".into(),
        "operandi.actorPose.delete".into(),
    ] {
        let hero = e.scene.animation.actors.list[0].id.to_string();
        let text = text.replace("HERO", &hero);
        go(&mut e, 12);
        let (before, steps) = (e.scene.clone(), e.history.undo.len());
        ok(&mut e, &text);
        assert_eq!(e.history.undo.len(), steps + 1, "{text}");
        let after = e.scene.clone();
        assert_ne!(after, before, "{text}");
        let back = reopened(&e);
        assert_eq!(back.animation, after.animation, "{text}");
        e.dispatch(Command::Undo).unwrap();
        assert_eq!(e.scene, before, "{text}");
        e.dispatch(Command::Redo).unwrap();
        assert_eq!(e.scene, after, "{text}");
        e.dispatch(Command::Undo).unwrap();
    }
}

#[test]
fn refusals_change_nothing() {
    let (mut e, ids) = items(1);
    let before = e.scene.clone();
    for text in [
        "operandi.action.new name:Walk",
        "operandi.action.activate action:99",
        "operandi.action.clear",
        "operandi.actor.new items:99",
        "operandi.actor.new name:\" \" from:empty",
        "operandi.actor.rename name:X",
        "operandi.actor.key",
    ] {
        assert!(line(&mut e, text).is_err(), "{text}");
        assert_eq!(e.scene, before, "{text}");
    }
    actor(&mut e, "Hero", &ids);
    assert!(line(&mut e, "operandi.action.interpolation type:wavy").is_err());
}

#[test]
fn a_deleted_item_leaves_its_actor() {
    let (mut e, _, action) = walk();
    e.dispatch(Command::DeleteItem).unwrap();
    let hero = &e.scene.animation.actors.list[0];
    assert!(hero.items.is_empty());
    assert_eq!(values(&e, action), 0);
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(values(&e, action), 1);
}

#[test]
fn import_brings_actors_along() {
    let (mut source, id, _) = walk();
    source.new_action("Run", false).unwrap();
    set_x(&mut source, id, 30.);
    pose(&mut source, "Wave", "");
    let (mut e, _) = items(1);
    actor(&mut e, "Hero", &[]);
    let scene = Box::new(reopened(&source));
    e.dispatch(Command::ImportScene { scene }).unwrap();
    let actors = &e.scene.animation.actors.list;
    assert_eq!(actors.len(), 2);
    assert_eq!(actors[1].name, "Hero (2)");
    let item = *actors[1].items.first().unwrap();
    let (first, active) = (actors[1].actions[0].id, actors[1].active);
    assert_eq!(active, Some(actors[1].actions[1].id));
    let wave = &actors[1].poses[0];
    assert_eq!(actors[1].active_pose, Some(wave.id));
    assert_eq!(wave.values.get(&ChannelKey::new(item, "pos.X")), Some(&30.));
    near(x(&e, item), 30.);
    activate(&mut e, first);
    plays(&mut e, item, [2., 3., 4.]);
    reopened(&e);
}

/// Stores a pose of the current actor; its id.
fn pose(e: &mut Editor, name: &str, how: &str) -> u64 {
    ok(e, &format!("operandi.actorPose.store name:{name} {how}"));
    e.scene.pose_or_active(None).unwrap().1.id
}

/// The channels the active pose holds, with their values.
fn posed(e: &Editor) -> Vec<(u64, String, f64)> {
    let values = &e.scene.pose_or_active(None).unwrap().1.values;
    let one = |(k, v): (&ChannelKey, &f64)| (k.item, k.channel.clone(), *v);
    values.iter().map(one).collect()
}

/// T7: stored at 12 of 0 to 4, set at 48.
#[test]
fn t7_a_pose_is_keyed_where_it_is_set() {
    let (mut e, ids) = items(1);
    key_x(&mut e, ids[0], 0., [0., 4.]);
    actor(&mut e, "Hero", &ids);
    go(&mut e, 12);
    let before = e.scene.animation.channels.clone();
    pose(&mut e, "Wave", "channels:animated");
    assert_eq!(e.scene.animation.channels, before, "storing moves nothing");
    assert_eq!(posed(&e), [(ids[0], "pos.X".into(), 2.)]);
    go(&mut e, 48);
    ok(&mut e, "operandi.actorPose.set");
    near(x(&e, ids[0]), 2.);
    let curve = &e.scene.animation.channels[&ChannelKey::new(ids[0], "pos.X")].curve;
    let keys: Vec<f64> = curve.keys.iter().map(|k| k.value).collect();
    assert_eq!(keys, [0., 4., 2.]);
}

/// PO-04, PO-05: on a channel with no keys the pose's key is the only one;
/// it goes into the active action, and the setup value stays.
#[test]
fn po04_po05_a_pose_keys_the_active_action() {
    let (mut e, ids) = items(1);
    set_x(&mut e, ids[0], 5.);
    let hero = actor(&mut e, "Hero", &ids);
    pose(&mut e, "Five", "channels:all transformsOnly:true");
    assert!(posed(&e).iter().all(|(_, c, _)| c.contains('.')));
    set_x(&mut e, ids[0], 8.);
    let run = action(&mut e, "Run");
    go(&mut e, 48);
    ok(&mut e, "operandi.actorPose.set");
    plays(&mut e, ids[0], [5., 5., 5.]);
    assert!(values(&e, run) > 0);
    e.activate_action(hero, None).unwrap();
    plays(&mut e, ids[0], [8., 8., 8.]);
}

/// PO-03 [ours]: Edited is what isn't at its setup value, at any time.
#[test]
fn po03_edited_compares_with_setup_and_an_empty_pose_is_refused() {
    let (mut e, id, _) = walk();
    go(&mut e, 12);
    pose(&mut e, "Mid", "");
    assert_eq!(posed(&e), [(id, "pos.X".into(), 3.)]);
    let (mut e, ids) = items(1);
    actor(&mut e, "Hero", &ids);
    for channels in ["edited", "animated"] {
        let text = format!("operandi.actorPose.store channels:{channels}");
        assert!(line(&mut e, &text).is_err(), "{channels}");
    }
    assert!(e.scene.animation.actors.list[0].poses.is_empty());
}

/// PO-06, PO-10: Update keeps the pose's channels; members bring and take
/// their values.
#[test]
fn po06_po10_poses_follow_their_channels_and_members() {
    let (mut e, ids) = items(2);
    for (id, value) in [(ids[0], 1.), (ids[1], 12.)] {
        key_x(&mut e, id, 0., [value, value]);
    }
    let hero = actor(&mut e, "Hero", &ids);
    pose(&mut e, "Both", "channels:animated");
    let first = [ids[0]];
    ok(
        &mut e,
        &format!("operandi.actorPose.remove items:{}", ids[1]),
    );
    assert_eq!(posed(&e).len(), 1);
    let add = format!("operandi.actorPose.add items:{} channels:animated", ids[1]);
    ok(&mut e, &add);
    assert_eq!(posed(&e).len(), 2);
    set_x(&mut e, ids[0], 6.);
    ok(&mut e, "operandi.actorPose.update");
    let held: Vec<f64> = posed(&e).iter().map(|p| p.2).collect();
    assert_eq!(held, [6., 12.]);
    e.scene.select_item(Some(ids[1]));
    e.dispatch(Command::DuplicateItem).unwrap();
    let copy = e.scene.selection.item.unwrap();
    assert!(posed(&e).contains(&(copy, "pos.X".into(), 12.)));
    e.remove_from_actor(hero, &first, &[]).unwrap();
    e.add_to_actor(hero, &first, &[]).unwrap();
    assert!(posed(&e).iter().all(|p| p.0 != ids[0]), "gone for good");
}

/// PO-07.
#[test]
fn po07_rename_duplicate_and_delete() {
    let (mut e, _, _) = walk();
    let wave = pose(&mut e, "Wave", "");
    ok(&mut e, "operandi.actorPose.duplicate");
    let (_, copy) = e.scene.pose_or_active(None).unwrap();
    assert_eq!(copy.name, "Wave (2)");
    assert_ne!(copy.id, wave);
    ok(
        &mut e,
        &format!("operandi.actorPose.rename pose:{wave} name:Point"),
    );
    ok(&mut e, "operandi.actorPose.delete");
    let hero = &e.scene.animation.actors.list[0];
    assert_eq!((hero.active_pose, hero.poses.len()), (None, 1));
    assert_eq!(hero.poses[0].name, "Point");
}

#[test]
fn query_reports_actors_as_json() {
    let (mut e, id, action) = walk();
    let text = line(&mut e, "operandi.actor.query").unwrap().unwrap();
    let json: serde_json::Value = serde_json::from_str(&text).unwrap();
    let hero = &json["actors"][0];
    assert_eq!(hero["name"], "Hero");
    assert_eq!(hero["active"], action);
    let held = &hero["actions"][0]["channels"][0];
    assert_eq!(held["channel"], format!("{id}:pos.X"));
    assert_eq!(held["keys"], 2);
}
