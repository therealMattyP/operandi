//! Onion skinning (spec OS-01..14): which copies an actor shows, and its
//! settings. 24 fps.
use operandi_core::anim::actors::onion::{OnionSkin, SkinActors, SkinItems, SkinMode};
use operandi_core::*;

#[track_caller]
fn ok(e: &mut Editor, text: &str) {
    if let Err(err) = command_line::run_line(e, text).expect("a headless command line") {
        panic!("{text}: {err}");
    }
}

#[track_caller]
fn refused(e: &mut Editor, text: &str) -> String {
    let result = command_line::run_line(e, text).expect("a headless command line");
    result.expect_err("should be refused")
}

fn go(e: &mut Editor, frame: i64) {
    ok(e, &format!("operandi.time.set frame:{frame}"));
}

/// An actor with one mesh keyed at `frames` in its action, and onion skins.
fn hero(frames: &[i64]) -> Editor {
    let mut e = Editor::default();
    e.scene.new_mesh().unwrap();
    e.scene.selection.mode = Mode::Item;
    let id = e.scene.items[0].id;
    e.scene.select_item(Some(id));
    ok(&mut e, "operandi.actor.new name:Hero");
    ok(&mut e, "operandi.action.new name:Walk");
    for &f in frames {
        go(&mut e, f);
        ok(&mut e, &format!("operandi.key.set channels:{id}:pos.X"));
    }
    ok(&mut e, "operandi.onionSkin.add");
    e
}

fn onion(e: &Editor) -> &OnionSkin {
    e.scene.animation.actors.list[0].onion.as_ref().unwrap()
}

/// The copies' frames, the nearest first on each side.
fn frames(e: &Editor) -> Vec<i64> {
    let skins = e.scene.onion_skins(&e.scene.animation.actors.list[0]);
    let frame = |s: &anim::actors::onion::Skin| e.scene.time.rate.frame_at(s.time);
    skins.iter().map(frame).collect()
}

/// OS-01, OS-13: the starting values, and each edit is one undo step.
#[test]
fn it_starts_as_measured_and_undoes_step_by_step() {
    let mut e = hero(&[0]);
    let start = onion(&e).clone();
    assert!(start.enabled && start.lazy);
    assert_eq!(
        (start.mode, start.before, start.after),
        (SkinMode::Frames, 1, 1)
    );
    assert_eq!(
        (start.frame_step, start.alpha, start.alpha_step),
        (5, 0.3, 0.1)
    );
    assert_eq!(
        (start.meshes, start.locators),
        (SkinItems::All, SkinItems::Selected)
    );
    refused(&mut e, "operandi.onionSkin.add");
    ok(&mut e, "operandi.onionSkin.set mode:keys colorBefore:1,0,0");
    ok(&mut e, "operandi.onionSkin.set before:3");
    assert_eq!(
        (onion(&e).color_before, onion(&e).before),
        ([1., 0., 0.], 3)
    );
    e.dispatch(Command::Undo).unwrap();
    assert_eq!((onion(&e).mode, onion(&e).before), (SkinMode::Keys, 1));
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(*onion(&e), start);
    ok(&mut e, "operandi.onionSkin.remove");
    assert!(e.scene.animation.actors.list[0].onion.is_none());
    refused(&mut e, "operandi.onionSkin.set before:2");
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(*onion(&e), start);
}

/// OS-02: what's out of range is refused and changes nothing.
#[test]
fn steps_and_shares_have_limits() {
    let mut e = hero(&[0]);
    for bad in [
        "before:6",
        "after:-1",
        "frameStep:0",
        "alpha:2",
        "mode:both",
        "colorAfter:1,2",
    ] {
        refused(&mut e, &format!("operandi.onionSkin.set {bad}"));
    }
    assert_eq!(*onion(&e), OnionSkin::default());
}

/// OS-06: every so many frames, also before the scene and past the keys.
#[test]
fn frames_mode_steps_from_the_current_time() {
    let mut e = hero(&[0, 12]);
    ok(&mut e, "operandi.onionSkin.set before:2 after:3");
    go(&mut e, 8);
    assert_eq!(frames(&e), [3, -2, 13, 18, 23]);
}

/// OS-07: the nearest keys strictly before and after, once each; with a
/// layer active, that layer's.
#[test]
fn keys_mode_takes_the_keys_that_are_edited() {
    let mut e = hero(&[0, 6, 12, 18]);
    ok(&mut e, "operandi.onionSkin.set mode:keys before:2 after:5");
    go(&mut e, 12);
    assert_eq!(
        frames(&e),
        [6, 0, 18],
        "the key at the current time is skipped"
    );
    go(&mut e, 8);
    assert_eq!(frames(&e), [6, 0, 12, 18]);
    ok(&mut e, "operandi.actionLayer.new type:additive");
    assert!(frames(&e).is_empty());
    let id = e.scene.items[0].id;
    go(&mut e, 15);
    ok(&mut e, &format!("operandi.key.set channels:{id}:pos.X"));
    go(&mut e, 8);
    assert_eq!(frames(&e), [15]);
}

/// OS-08: the actor's and its active action's markers, not the scene's or
/// a member's. They go with their owner.
#[test]
fn markers_mode_takes_the_actors_markers() {
    let mut e = hero(&[0, 12]);
    ok(
        &mut e,
        "operandi.onionSkin.set mode:markers before:3 after:3",
    );
    for (frame, line) in [
        (2, "operandi.marker.add scene:true"),
        (4, "operandi.marker.add"),
        (6, "operandi.onionSkin.addMarker"),
        (20, "operandi.onionSkin.addMarker to:action"),
    ] {
        go(&mut e, frame);
        ok(&mut e, line);
    }
    go(&mut e, 10);
    assert_eq!(frames(&e), [6, 20]);
    assert_eq!(e.visible_markers().len(), 4);
    ok(&mut e, "operandi.action.delete");
    assert_eq!(e.scene.animation.markers.len(), 3);
    ok(&mut e, "operandi.actor.delete");
    assert_eq!(e.scene.animation.markers.len(), 2);
}

/// OS-05: 30, 20, 10, 10, 10 percent, and the colours lose 20% a step.
#[test]
fn further_copies_fade_as_measured() {
    let mut e = hero(&[0]);
    ok(&mut e, "operandi.onionSkin.set before:5 after:0");
    let skins = e.scene.onion_skins(&e.scene.animation.actors.list[0]);
    let near = |a: f64, b: f64| (a - b).abs() < 1e-9;
    for (skin, alpha) in skins.iter().zip([0.3, 0.2, 0.1, 0.1, 0.1]) {
        assert!(near(skin.alpha, alpha), "{skin:?}");
    }
    assert_eq!(skins[0].color, [0.5, 1., 0.5]);
    let grey = 0.299 * 0.5 + 0.587 + 0.114 * 0.5;
    assert!(near(skins[4].color[0], 0.5 + (grey - 0.5) * 0.8));
}

/// OS-09, OS-10: which items, and nothing without an active action.
#[test]
fn copies_need_an_action_and_an_item_that_is_asked_for() {
    let mut e = hero(&[0]);
    let id = e.scene.items[0].id;
    let items = |e: &Editor| e.scene.onion_items(&e.scene.animation.actors.list[0]);
    assert_eq!(items(&e), [id]);
    ok(&mut e, "operandi.onionSkin.set meshes:selected");
    e.dispatch(Command::SelectItems(vec![])).unwrap();
    assert!(items(&e).is_empty());
    ok(&mut e, "operandi.onionSkin.set meshes:all");
    assert_eq!(items(&e), [id]);
    ok(&mut e, "operandi.action.activate action:none");
    assert!(frames(&e).is_empty());
}

/// OS-11: the app-wide choice isn't undoable, and the settings are saved.
#[test]
fn settings_save_and_the_app_wide_choice_is_apart() {
    let mut e = hero(&[0]);
    ok(&mut e, "operandi.onionSkin.set alpha:0.5");
    ok(&mut e, "operandi.onionSkin.show actors:all everyView:true");
    e.dispatch(Command::Undo).unwrap();
    assert_eq!(onion(&e).alpha, 0.3);
    assert_eq!(e.onion_view.actors, SkinActors::All);
    assert!(e.onion_view.every_view);
    let saved = serde_json::to_string(&e.scene.animation).unwrap();
    let back: animation::Animation = serde_json::from_str(&saved).unwrap();
    assert_eq!(back, *e.scene.animation);
}

/// OS-09: a copy stands where the whole scene puts the item at its time.
#[test]
fn copies_stand_where_the_item_is_at_their_time() {
    let mut e = hero(&[0]);
    let id = e.scene.items[0].id;
    let mut transform = e.scene.items[0].transform.clone();
    go(&mut e, 10);
    transform.translation.x = 10.;
    let item = id;
    e.dispatch(Command::ItemTransform { item, transform })
        .unwrap();
    ok(&mut e, &format!("operandi.key.set channels:{id}:pos.X"));
    go(&mut e, 5);
    let shapes = e.scene.onion_shapes(&e.scene.animation.actors.list[0]);
    let at: Vec<f64> = shapes.iter().map(|s| s.items[0].world.w_axis.x).collect();
    assert_eq!(at, [0., 10.]);
    assert!(shapes.iter().all(|s| s.items[0].mesh.is_some()));
}
