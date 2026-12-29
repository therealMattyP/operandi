//! The Actors and Actions row under the timeline (AA-50).
use crate::tests::{box_app, draw, key};
use crate::*;

const SIZE: egui::Vec2 = egui::vec2(1400., 900.);

fn frames(a: &mut Operandi, ctx: &Context, n: usize) {
    for _ in 0..n {
        let _ = draw(a, ctx, SIZE, vec![]);
    }
}

fn panel(ctx: &Context) -> Option<Rect> {
    egui::containers::panel::PanelState::load(ctx, Id::new("actors")).map(|s| s.rect)
}

/// The app in Items mode with its box selected and the timeline open.
fn app(ctx: &Context) -> Operandi {
    let mut a = box_app();
    a.run(Command::Mode(Mode::Item));
    a.timeline.open = true;
    frames(&mut a, ctx, 2);
    a
}

/// Opens `ask`'s dialog the way its menu entry does and answers it.
fn answer(a: &mut Operandi, ctx: &Context, open: impl FnOnce(&mut Operandi), pressed: Key) {
    open(a);
    frames(a, ctx, 2);
    assert!(a.actors_ui.asking(), "{}", a.status);
    let _ = draw(a, ctx, SIZE, vec![key(pressed)]);
    frames(a, ctx, 1);
    assert!(!a.actors_ui.asking(), "{}", a.status);
}

#[test]
fn the_row_shows_under_the_timeline_once_there_is_an_actor() {
    let ctx = Context::default();
    let mut a = app(&ctx);
    assert_ne!(a.layouts.current, "Animate");
    assert_eq!(panel(&ctx), None);
    a.execute("operandi.actor.new name:Hero");
    frames(&mut a, &ctx, 2);
    let row = panel(&ctx).expect("the row is drawn");
    assert!(row.top() >= a.timeline.rect.bottom() - 1., "{row:?}");
}

#[test]
fn key_actor_wears_its_own_icon() {
    let ctx = Context::default();
    let mut a = app(&ctx);
    let drawn = |a: &mut Operandi| {
        frames(a, &ctx, 2);
        let out = draw(a, &ctx, SIZE, vec![]);
        crate::button_badge::icon_count(&ctx, &out, icons::Icon::KeyActor)
    };
    assert_eq!(drawn(&mut a), 0, "no row, no button");
    a.execute("operandi.actor.new name:Hero");
    assert_eq!(drawn(&mut a), 1);
}

#[test]
fn the_dialogs_make_and_delete_actors_and_actions() {
    use super::actors_bar::Ask;
    let ctx = Context::default();
    let mut a = app(&ctx);
    let ask = |ask| move |a: &mut Operandi| a.open_actors_dialog(ask);
    answer(&mut a, &ctx, ask(Ask::NewActor), Key::Escape);
    assert!(a.editor.scene.animation.actors.list.is_empty());
    answer(&mut a, &ctx, ask(Ask::NewActor), Key::Enter);
    let actor = a.editor.scene.animation.actors.list[0].clone();
    assert_eq!((actor.name.as_str(), actor.items.len()), ("Actor", 1));
    answer(&mut a, &ctx, ask(Ask::NewAction), Key::Enter);
    let active = a.editor.scene.animation.actors.list[0].active.unwrap();
    answer(&mut a, &ctx, ask(Ask::DuplicateAction(active)), Key::Enter);
    let actions = &a.editor.scene.animation.actors.list[0].actions;
    assert_eq!(actions.len(), 2);
    assert_eq!(actions[1].name, "Action (2)");
    // UIC-97: the confirmations change nothing on Esc.
    for (what, pressed, left) in [
        (Ask::DeleteAction(active), Key::Escape, 2),
        (Ask::DeleteAction(active), Key::Enter, 1),
    ] {
        answer(&mut a, &ctx, ask(what), pressed);
        assert_eq!(a.editor.scene.animation.actors.list[0].actions.len(), left);
    }
    answer(&mut a, &ctx, ask(Ask::DeleteActor(actor.id)), Key::Enter);
    assert!(a.editor.scene.animation.actors.list.is_empty());
}

/// PO-01, PO-07: the pose dialogs, with their choices left as they open.
#[test]
fn the_pose_dialogs_store_and_delete() {
    use super::actor_poses_bar::AskPose;
    use super::actors_bar::Ask;
    let ctx = Context::default();
    let mut a = app(&ctx);
    a.execute("operandi.actor.new name:Hero");
    let id = a.editor.scene.selected_items()[0];
    a.execute(&format!("operandi.key.set channels:{id}:pos.X"));
    let mut transform = a.editor.scene.item(id).unwrap().transform.clone();
    transform.translation.x = 3.;
    a.run(Command::ItemTransform {
        item: id,
        transform,
    });
    let ask = |ask| move |a: &mut Operandi| a.open_actors_dialog(Ask::Pose(ask));
    answer(&mut a, &ctx, ask(AskPose::Store), Key::Enter);
    let hero = a.editor.scene.animation.actors.list[0].clone();
    assert_eq!((hero.poses.len(), hero.poses[0].values.len()), (1, 1));
    let pose = hero.active_pose.unwrap();
    answer(&mut a, &ctx, ask(AskPose::Duplicate(pose)), Key::Enter);
    answer(&mut a, &ctx, ask(AskPose::Delete(pose)), Key::Enter);
    let hero = &a.editor.scene.animation.actors.list[0];
    assert_eq!(hero.poses.len(), 1);
    assert_eq!(hero.poses[0].name, "Pose (2)");
}

/// AA-30: Auto Fit is the app's, not the scene's, and is kept in a file.
#[test]
fn auto_fit_is_kept_between_runs() {
    let ctx = Context::default();
    let mut a = app(&ctx);
    assert!(!a.editor.action_auto_fit);
    a.execute("operandi.action.autoFit on:true");
    frames(&mut a, &ctx, 1);
    a.editor.action_auto_fit = false;
    a.action_preferences = None;
    frames(&mut a, &ctx, 1);
    assert!(a.editor.action_auto_fit);
}

/// The suggested name opens selected, so typing replaces it.
#[test]
fn typing_replaces_the_suggested_name() {
    use super::actors_bar::Ask;
    let ctx = Context::default();
    let mut a = app(&ctx);
    a.open_actors_dialog(Ask::NewActor);
    frames(&mut a, &ctx, 3);
    let _ = draw(&mut a, &ctx, SIZE, vec![Event::Text("Hero".into())]);
    let _ = draw(&mut a, &ctx, SIZE, vec![key(Key::Enter)]);
    frames(&mut a, &ctx, 2);
    let actors = &a.editor.scene.animation.actors.list;
    assert_eq!(actors.first().map(|a| a.name.as_str()), Some("Hero"));
}

/// AL-05, AL-10: the layer dialogs, and the first mask's question.
#[test]
fn the_layer_dialogs_mask_and_delete() {
    use super::action_layers_bar::AskLayer;
    use super::actors_bar::Ask;
    let ctx = Context::default();
    let mut a = app(&ctx);
    let id = a.editor.scene.selected_items()[0];
    a.execute(&format!("operandi.key.set channels:{id}:pos.X"));
    a.execute("operandi.actor.new name:Hero");
    a.execute("operandi.action.new name:Walk transfer:true");
    a.execute("operandi.actionLayer.new type:override");
    let layer = |a: &Operandi| a.editor.scene.layer_or_active(None).unwrap().2.clone();
    let first = layer(&a).id;
    let ask = |ask| move |a: &mut Operandi| a.open_actors_dialog(Ask::Layer(ask));
    let what = AskLayer::Mask {
        layer: first,
        items: true,
    };
    answer(&mut a, &ctx, ask(what), Key::Enter);
    assert!(layer(&a).mask.unwrap().items.contains(&id));
    answer(&mut a, &ctx, ask(AskLayer::Rename(first)), Key::Enter);
    assert_eq!(layer(&a).name, "Override");
    answer(&mut a, &ctx, ask(AskLayer::Delete(first)), Key::Escape);
    assert_eq!(layer(&a).id, first);
    answer(&mut a, &ctx, ask(AskLayer::Delete(first)), Key::Enter);
    assert!(a.editor.scene.layer_or_active(None).is_err());
}

/// DA-07: the Graph Editor lists the drivers of the selected items' actor,
/// by the actor's and action's names.
#[test]
fn the_graph_editor_lists_a_driven_actions_drivers() {
    use operandi_core::animation::ChannelKey;
    let ctx = Context::default();
    let mut a = app(&ctx);
    let id = a.editor.scene.selected_items()[0];
    a.execute(&format!("operandi.key.set channels:{id}:pos.X"));
    a.execute("operandi.actor.new name:Hero");
    a.execute("operandi.action.new name:Walk transfer:true");
    a.execute("operandi.drivenAction.set");
    a.execute("operandi.drivenAction.keyForward");
    let action = a.editor.scene.animation.actors.list[0].actions[0].id;
    let driver = ChannelKey::new(action, "Driver");
    let label = crate::anim::channel_panel_ui::row_label(&a.editor.scene, &driver);
    assert_eq!(label, "Hero Walk : Driver");
    a.graph.open = true;
    let listed = |a: &mut Operandi| {
        frames(a, &ctx, 2);
        a.graph.shown_keys.contains(&driver.text())
    };
    assert!(listed(&mut a), "with the item selected");
    a.editor.scene.selection.item = None;
    a.editor.scene.selection.also.clear();
    a.editor.anim.selected_channels.clear();
    assert!(!listed(&mut a));
    a.execute("operandi.drivenAction.selectDrivers");
    assert!(listed(&mut a), "Select Drivers alone shows them");
    let tracks = a.track_list();
    assert!(tracks.iter().any(|t| t.label == "Hero Walk"));
}
