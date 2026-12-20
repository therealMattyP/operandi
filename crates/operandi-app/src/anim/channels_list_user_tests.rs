//! User channels in the Channels panel (channels_list_user.rs, CHL-25,
//! 70..78): the add row, the three dialogs, undo and save/reopen.
use crate::anim::channels_list_ui::RowFor;
use crate::anim::channels_list_user::*;
use crate::form::{self, Value};
use crate::tests::box_app;
use crate::tree_list::{ClickHow, TreeEvent};
use crate::*;
use operandi_core::animation::ChannelKey;

const SIZE: Vec2 = vec2(420., 900.);

fn frame(a: &mut Operandi, ctx: &Context) {
    let input = egui::RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, SIZE)),
        ..Default::default()
    };
    let _ = ctx.run(input, |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| {
            let rect = ui.max_rect();
            a.channels_list_panel(ui, rect);
        });
    });
}

fn app() -> (Operandi, Context, u64) {
    let mut a = box_app();
    a.run(Command::Mode(Mode::Item));
    let id = a.editor.scene.active().unwrap().id;
    a.execute(&format!("select.item item:{id}"));
    let ctx = Context::default();
    theme::install(&ctx);
    frame(&mut a, &ctx);
    (a, ctx, id)
}

fn set(a: &mut Operandi, key: &str, v: Value) {
    a.channels_list
        .user_dialog
        .as_mut()
        .expect("a dialog is open")
        .form
        .values
        .set(key, v);
}

/// Clicks the add row, fills the dialog and presses OK's path directly.
fn create(a: &mut Operandi, ctx: &Context, id: u64, name: &str, ty: usize, mode: usize) {
    let row = a
        .channels_list
        .rows
        .iter()
        .position(|r| *r == RowFor::AddUser(id))
        .expect("the add row") as u32;
    let _ = a.channels_list_event(TreeEvent::Click {
        key: row,
        how: ClickHow::Only,
    });
    assert!(a.channels_list.user_dialog.is_some());
    set(a, "name", Value::Text(name.into()));
    set(a, "type", Value::Choice(ty));
    set(a, "mode", Value::Choice(mode));
    let open = a.channels_list.user_dialog.take().unwrap();
    let line = create_line(id, &open.form.values).unwrap();
    a.channels_list.user_dialog = Some(open);
    a.execute_dialog_line(&line).unwrap();
    a.channels_list.user_dialog = None;
    frame(a, ctx);
}

fn user<'a>(a: &'a Operandi, id: u64, name: &str) -> Option<&'a operandi_core::rig::UserChannel> {
    a.editor
        .scene
        .animation
        .rig
        .user
        .iter()
        .find(|u| u.item == id && u.name == name)
}

#[test]
fn the_add_row_ends_the_item_node_and_opens_the_create_dialog() {
    let (mut a, _ctx, id) = app();
    assert_eq!(a.channels_list.rows.last(), Some(&RowFor::AddUser(id)));
    let rows = create_rows();
    let keys: Vec<&str> = rows.iter().map(|r| r.key.as_str()).collect();
    // CHL-70: this order, top to bottom.
    assert_eq!(
        keys,
        [
            "display", "name", "type", "mode", "default", "use_min", "min", "use_max", "max"
        ]
    );
    let row = (a.channels_list.rows.len() - 1) as u32;
    let _ = a.channels_list_event(TreeEvent::Click {
        key: row,
        how: ClickHow::Only,
    });
    assert_eq!(
        a.channels_list
            .user_dialog
            .as_ref()
            .map(|d| d.action.clone()),
        Some(UserAction::Create { item: id })
    );
}

#[test]
fn created_channels_show_up_in_the_panel_one_undo_step_and_survive_save() {
    let (mut a, ctx, id) = app();
    let steps = a.editor.history.undo.len();
    create(&mut a, &ctx, id, "crank", 2, 0);
    assert_eq!(a.editor.history.undo.len(), steps + 1);
    assert_eq!(user(&a, id, "crank").unwrap().ty.name(), "angle");
    assert!(
        a.channels_list
            .rows
            .contains(&RowFor::Channel(vec![ChannelKey::new(id, "crank")]))
    );
    // A divider and a string have no value but are listed too (CHL-74).
    create(&mut a, &ctx, id, "section", 8, 0);
    create(&mut a, &ctx, id, "note", 7, 0);
    for n in ["section", "note"] {
        assert!(
            a.channels_list
                .rows
                .contains(&RowFor::Channel(vec![ChannelKey::new(id, n)])),
            "{n}"
        );
    }
    // A vector mode makes one row per component (CHL-72).
    create(&mut a, &ctx, id, "off", 1, 2);
    for part in ["off.X", "off.Y", "off.Z"] {
        assert!(
            a.channels_list
                .rows
                .contains(&RowFor::Channel(vec![ChannelKey::new(id, part)]))
        );
    }
    let back = operandi_core::persistence::decode(
        &operandi_core::persistence::encode(&a.editor.scene).unwrap(),
    )
    .unwrap();
    assert_eq!(back.animation.rig, a.editor.scene.animation.rig);
    // Undo takes the last one away.
    a.run(Command::Undo);
    assert!(user(&a, id, "off").is_none());
}

#[test]
fn bad_input_keeps_the_dialog_open_with_the_reason() {
    let (mut a, _ctx, id) = app();
    a.channels_list.open_create(id);
    // No name (CHL-70).
    let v = a
        .channels_list
        .user_dialog
        .as_ref()
        .unwrap()
        .form
        .values
        .clone();
    assert!(create_line(id, &v).is_err());
    // RGB with an angle is refused by the command (CHL-73), nothing added.
    set(&mut a, "name", Value::Text("tint".into()));
    set(&mut a, "type", Value::Choice(2));
    set(&mut a, "mode", Value::Choice(3));
    let mut open = a.channels_list.user_dialog.take().unwrap();
    assert!(!a_run(&mut a, &mut open));
    assert!(open.form.error.is_some());
    assert!(user(&a, id, "tint").is_none());
}

fn a_run(a: &mut Operandi, open: &mut UserDialog) -> bool {
    let line = create_line(item_of(open), &open.form.values).unwrap();
    match a.execute_dialog_line(&line) {
        Ok(()) => true,
        Err(e) => {
            open.form.error = Some(e);
            false
        }
    }
}

fn item_of(open: &UserDialog) -> u64 {
    match open.action {
        UserAction::Create { item } => item,
        _ => unreachable!(),
    }
}

#[test]
fn edit_retype_and_delete_are_one_undo_step_each_and_keep_place() {
    let (mut a, ctx, id) = app();
    create(&mut a, &ctx, id, "crank", 2, 0);
    create(&mut a, &ctx, id, "other", 0, 0);
    let key = ChannelKey::new(id, "crank");
    let scene = a.editor.scene.clone();
    // Edit (CHL-75): rename + default + range.
    assert!(a.channels_list.open_edit(&scene, &key));
    set(&mut a, "name", Value::Text("spin".into()));
    set(&mut a, "default", Value::Number(0.5));
    set(&mut a, "use_max", Value::Bool(true));
    set(&mut a, "max", Value::Number(2.));
    let open = a.channels_list.user_dialog.take().unwrap();
    let UserAction::Edit { item, name } = &open.action else {
        panic!()
    };
    let steps = a.editor.history.undo.len();
    let line = edit_line(*item, name, &open.form.values).unwrap();
    a.execute_dialog_line(&line).unwrap();
    assert_eq!(a.editor.history.undo.len(), steps + 1);
    let u = user(&a, id, "spin").unwrap();
    assert_eq!((u.default, u.max, u.min), (0.5, Some(2.), None));
    // Unticking the range removes it (CHL-75's Remove buttons).
    let key = ChannelKey::new(id, "spin");
    let scene = a.editor.scene.clone();
    assert!(a.channels_list.open_edit(&scene, &key));
    set(&mut a, "use_max", Value::Bool(false));
    let open = a.channels_list.user_dialog.take().unwrap();
    let line = edit_line(id, "spin", &open.form.values).unwrap();
    a.execute_dialog_line(&line).unwrap();
    assert_eq!(user(&a, id, "spin").unwrap().max, None);
    // Change type (CHL-76): same name, same place.
    let order = |a: &Operandi| -> Vec<String> {
        a.editor
            .scene
            .animation
            .rig
            .user
            .iter()
            .map(|u| u.name.clone())
            .collect()
    };
    let before = order(&a);
    let scene = a.editor.scene.clone();
    assert!(a.channels_list.open_retype(&scene, &key));
    set(&mut a, "type", Value::Choice(1));
    let open = a.channels_list.user_dialog.take().unwrap();
    let line = retype_line(id, "spin", &open.form.values);
    let steps = a.editor.history.undo.len();
    a.execute_dialog_line(&line).unwrap();
    assert_eq!(a.editor.history.undo.len(), steps + 1);
    assert_eq!(order(&a), before);
    assert_eq!(user(&a, id, "spin").unwrap().ty.name(), "distance");
    // Delete (CHL-77): the others keep their order.
    let steps = a.editor.history.undo.len();
    for l in delete_lines(&a.editor.scene, std::slice::from_ref(&key)) {
        a.execute(&l);
    }
    assert_eq!(a.editor.history.undo.len(), steps + 1);
    assert_eq!(order(&a), ["other"]);
    a.run(Command::Undo);
    assert_eq!(order(&a), before);
}

#[test]
fn built_in_channels_get_no_user_dialogs() {
    let (mut a, _ctx, id) = app();
    let scene = a.editor.scene.clone();
    let key = ChannelKey::new(id, "pos.X");
    assert!(!a.channels_list.open_edit(&scene, &key));
    assert!(!a.channels_list.open_retype(&scene, &key));
    assert!(a.channels_list.user_dialog.is_none());
    assert!(delete_lines(&scene, &[key]).is_empty());
    let _ = form::Outcome::Open;
}

/// #1103: the Create User Channel dialog stays open while its fields are
/// clicked and typed in (the old small panel closed on every click), and
/// closes only on OK or Cancel. Real pointer and key events, whole app.
#[test]
fn clicking_and_typing_in_the_create_dialog_keeps_it_open() {
    use crate::tests::{draw, pointer};
    const APP: Vec2 = vec2(1440., 900.);
    let (mut a, ctx, id) = app();
    a.channels_list.open_create(id);
    for _ in 0..3 {
        draw(&mut a, &ctx, APP, vec![]);
    }
    let rects = |a: &Operandi| {
        a.channels_list
            .user_dialog
            .as_ref()
            .expect("the dialog stays open")
            .form
            .row_rects()
            .to_vec()
    };
    let click = |a: &mut Operandi, at: Pos2| {
        draw(
            a,
            &ctx,
            APP,
            vec![
                Event::PointerMoved(at),
                pointer(at, true, Modifiers::NONE),
                pointer(at, false, Modifiers::NONE),
            ],
        );
        draw(a, &ctx, APP, vec![]);
    };
    // Channel Name (row 1): click, type.
    let name = rects(&a)[1].field.center();
    click(&mut a, name);
    draw(&mut a, &ctx, APP, vec![Event::Text("crank".into())]);
    // Default Value (row 4), then the Use Minimum check (row 5).
    let default = rects(&a)[4].field.center();
    click(&mut a, default);
    let use_min = rects(&a)[5].field.center();
    click(&mut a, use_min);
    let open = a.channels_list.user_dialog.as_ref().expect("still open");
    assert_eq!(open.form.values.text("name"), "crank");
    assert!(open.form.values.bool("use_min"), "the check took the click");
    assert!(user(&a, id, "crank").is_none(), "nothing made before OK");
}
