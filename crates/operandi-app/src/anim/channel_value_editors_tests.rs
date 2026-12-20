//! The Channels panel's value cells (channel_value_editors.rs): each type
//! reads and edits its own way, merged rows set every item as one undo
//! step, greyed rows refuse.
use crate::anim::channel_value_editors::{
    Edit, ValueKind, edit_lines, greyed, refusal, shown_text, value_kind,
};
use crate::tests::box_app;
use crate::*;
use operandi_core::animation::ChannelKey;

fn app() -> (Operandi, u64) {
    let mut a = box_app();
    a.run(Command::Mode(Mode::Item));
    let id = a.editor.scene.active().unwrap().id;
    a.execute(&format!("select.item item:{id}"));
    (a, id)
}

fn add(a: &mut Operandi, id: u64, extra: &str) {
    a.execute(&format!("operandi.rig.userChannelAdd item:{id} {extra}"));
}

/// Applies an edit to `keys` the way the panel does.
fn edit(a: &mut Operandi, keys: &[ChannelKey], e: &Edit) {
    let lines = edit_lines(&a.editor.scene, keys, e);
    a.channels_list_run(lines);
}

fn text(a: &Operandi, key: &ChannelKey) -> String {
    shown_text(&a.editor.scene, key).unwrap_or_default()
}

#[test]
fn each_type_has_its_kind_and_reads_its_own_way() {
    let (mut a, id) = app();
    add(&mut a, id, "name:on type:boolean");
    add(&mut a, id, "name:pick type:choice choices:Low,Mid,High");
    add(&mut a, id, "name:note type:string");
    add(&mut a, id, "name:rule type:divider");
    add(&mut a, id, "name:amount type:percentage default:0.5");
    let k = |n: &str| ChannelKey::new(id, n);
    let s = &a.editor.scene;
    assert_eq!(value_kind(s, &k("on")), ValueKind::Bool);
    assert_eq!(
        value_kind(s, &k("pick")),
        ValueKind::Choice(vec!["Low".into(), "Mid".into(), "High".into()])
    );
    assert_eq!(value_kind(s, &k("note")), ValueKind::Text);
    assert_eq!(value_kind(s, &k("rule")), ValueKind::Divider);
    assert_eq!(value_kind(s, &k("amount")), ValueKind::Number);
    assert_eq!(value_kind(s, &k("pos.X")), ValueKind::Number);
    assert_eq!(text(&a, &k("on")), "False");
    assert_eq!(text(&a, &k("pick")), "Low");
    assert_eq!(text(&a, &k("rule")), "Divider");
    assert!(greyed(s, &[k("rule")]), "dividers are greyed (CHL-99)");
    assert!(!greyed(s, &[k("on")]));
    assert!(refusal(s, &k("on")).is_none());
}

#[test]
fn string_and_divider_user_channels_are_listed() {
    let (mut a, id) = app();
    add(&mut a, id, "name:note type:string");
    add(&mut a, id, "name:rule type:divider");
    let list = crate::anim::channels_list_ui::listed_channels(&a.editor.scene, id);
    assert!(list.contains(&"note".to_string()) && list.contains(&"rule".to_string()));
}

#[test]
fn every_type_edits_and_undo_restores() {
    let (mut a, id) = app();
    add(&mut a, id, "name:on type:boolean");
    add(&mut a, id, "name:pick type:choice choices:Low,Mid,High");
    add(&mut a, id, "name:note type:string");
    let k = |n: &str| ChannelKey::new(id, n);
    for (key, e, want, was) in [
        (k("on"), Edit::Number(1.), "True", "False"),
        (k("pick"), Edit::Index(2), "High", "Low"),
        (k("note"), Edit::Text("a b c".into()), "a b c", ""),
    ] {
        let steps = a.editor.history.undo.len();
        edit(&mut a, std::slice::from_ref(&key), &e);
        assert_eq!(text(&a, &key), want, "{}", a.status);
        assert_eq!(a.editor.history.undo.len(), steps + 1);
        a.run(Command::Undo);
        assert_eq!(text(&a, &key), was);
    }
}

#[test]
fn a_typed_value_clamps_to_the_range() {
    let (mut a, id) = app();
    add(&mut a, id, "name:amount type:percentage min:0 max:1");
    let key = ChannelKey::new(id, "amount");
    edit(&mut a, std::slice::from_ref(&key), &Edit::Number(5.));
    assert_eq!(
        operandi_core::animation::read(&a.editor.scene, &key),
        Some(1.)
    );
    edit(&mut a, std::slice::from_ref(&key), &Edit::Number(-2.));
    assert_eq!(
        operandi_core::animation::read(&a.editor.scene, &key),
        Some(0.)
    );
}

#[test]
fn item_links_show_names_and_pick_none() {
    let (mut a, _) = app();
    let light = a
        .editor
        .scene
        .add_light(Default::default(), Default::default())
        .unwrap();
    let target = a.editor.scene.active().unwrap().id;
    let key = ChannelKey::new(light, "prototype");
    assert_eq!(value_kind(&a.editor.scene, &key), ValueKind::ItemRef);
    assert_eq!(text(&a, &key), "(none)");
    edit(
        &mut a,
        std::slice::from_ref(&key),
        &Edit::Item(Some(target)),
    );
    let name = a.editor.scene.item(target).unwrap().name.clone();
    assert_eq!(text(&a, &key), name, "{}", a.status);
    edit(&mut a, std::slice::from_ref(&key), &Edit::Item(None));
    assert_eq!(text(&a, &key), "(none)");
}

#[test]
fn a_merged_row_sets_every_item_in_one_undo_step() {
    let (mut a, first) = app();
    let second = a.editor.scene.add_group_locator().unwrap();
    assert_ne!(first, second);
    for id in [first, second] {
        add(&mut a, id, "name:on type:boolean");
    }
    let keys = [ChannelKey::new(first, "on"), ChannelKey::new(second, "on")];
    let steps = a.editor.history.undo.len();
    edit(&mut a, &keys, &Edit::Number(1.));
    assert!(keys.iter().all(|k| text(&a, k) == "True"));
    assert_eq!(a.editor.history.undo.len(), steps + 1, "one undo step");
    a.run(Command::Undo);
    assert!(keys.iter().all(|k| text(&a, k) == "False"));
}

#[test]
fn a_frame_draws_every_kind_of_cell() {
    let (mut a, id) = app();
    add(&mut a, id, "name:on type:boolean");
    add(&mut a, id, "name:pick type:choice choices:Low,Mid,High");
    add(&mut a, id, "name:note type:string");
    add(&mut a, id, "name:rule type:divider");
    let ctx = Context::default();
    theme::install(&ctx);
    for _ in 0..2 {
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(420., 900.))),
            ..Default::default()
        };
        let _ = ctx.run(input, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                let rect = ui.max_rect();
                a.channels_list_panel(ui, rect);
            });
        });
    }
}
