//! A group's name and ports in the side panel (NG-217, NG-311g).
use super::super::material_canvas::tests::{app, frame};
use super::super::material_groups::tests::select;
use super::super::material_wires::tests::source;
use super::*;
use eframe::egui::{Context, Event, Key, Modifiers};

fn view(app: &mut Operandi, selected: Option<&str>) -> GroupView {
    let level = app.material_level().unwrap();
    group_view(&level, &app.graph_window.inside, selected).expect("a group")
}

fn ask(app: &mut Operandi, selected: Option<&str>, what: GroupAsk) -> usize {
    let g = view(app, selected);
    let mark = app.editor.history.undo.len();
    app.material_group_asks(&g, vec![what]);
    app.editor.history.undo.len() - mark
}

#[test]
fn a_group_is_renamed_from_its_card_and_from_inside() {
    let (mut app, _) = app();
    select(&mut app, &["group:Wear"]);
    let card = Some("group:Wear");
    assert_eq!(ask(&mut app, card, GroupAsk::Rename("Worn".into())), 1);
    assert!(app.graph_window.level.shell.selected.contains("group:Worn"));
    assert_eq!(view(&mut app, Some("group:Worn")).name, "Worn");
    app.material_go_in("group:Worn");
    assert_eq!(ask(&mut app, None, GroupAsk::Rename("Old".into())), 1);
    assert_eq!(view(&mut app, None).name, "Old", "{}", app.status);
    assert_eq!(app.graph_window.inside[0].1, "Old");
    // A name that is taken changes nothing.
    assert_eq!(ask(&mut app, None, GroupAsk::Rename("Mix".into())), 0);
    assert_eq!(app.status, "This level already has something called Mix");
}

#[test]
fn ports_are_renamed_and_removed_with_their_wires() {
    let (mut app, _) = app();
    let card = Some("group:Wear");
    let rename = GroupAsk::Port {
        port: "rough".into(),
        to: "gloss".into(),
    };
    assert_eq!(ask(&mut app, card, rename), 1, "{}", app.status);
    let fed = source(&mut app, "free:Surface.specular_roughness");
    assert_eq!(fed.as_deref(), Some("group:Wear.gloss"));
    let remove = GroupAsk::Remove {
        output: true,
        port: "gloss".into(),
    };
    assert_eq!(ask(&mut app, card, remove), 1);
    // One outside and one inside.
    assert_eq!(app.status, "Removed gloss and 2 wires");
    assert_eq!(source(&mut app, "free:Surface.specular_roughness"), None);
    let g = view(&mut app, card);
    assert_eq!((g.inputs, g.outputs), (vec!["amount".into()], vec![]));
}

#[test]
fn ports_move_among_their_own_side() {
    let (mut app, id) = app();
    app.execute(&format!(
        "operandi.graph.groupPortAdd level:mtlx:{id} group:group:Wear name:more feeds:free:Half.in2"
    ));
    app.material_go_in("group:Wear");
    assert_eq!(view(&mut app, None).inputs, ["amount", "more"]);
    let up = GroupAsk::Move {
        port: "more".into(),
        index: 0,
    };
    assert_eq!(ask(&mut app, None, up), 1, "{}", app.status);
    assert_eq!(view(&mut app, None).inputs, ["more", "amount"]);
}

#[test]
fn the_panel_draws_for_a_card_inside_it_and_for_several_nodes() {
    let (mut app, _) = app();
    let ctx = Context::default();
    frame(&mut app, &ctx, vec![]);
    for nodes in [&["group:Wear"][..], &["group:Wear", "free:Mix"]] {
        select(&mut app, nodes);
        frame(&mut app, &ctx, vec![]);
        assert_eq!(app.graph_window.level.shell.selected.len(), nodes.len());
    }
    app.material_go_in("group:Wear");
    frame(&mut app, &ctx, vec![]);
    assert!(app.graph_window.level.naming.is_none());
}

#[test]
fn a_name_half_typed_on_another_group_is_dropped() {
    let (mut app, _) = app();
    let ctx = Context::default();
    // As the app draws: once a frame.
    ctx.options_mut(|o| o.max_passes = std::num::NonZeroUsize::MIN);
    // The first frame opens the level, with nothing selected.
    frame(&mut app, &ctx, vec![]);
    select(&mut app, &["group:Wear"]);
    let typed = |group: &str| Naming {
        group: group.into(),
        port: Some("rough".into()),
        was: "rough".into(),
        text: "glo".into(),
        opening: true,
    };
    app.graph_window.level.naming = Some(typed("Other"));
    frame(&mut app, &ctx, vec![]);
    assert_eq!(app.graph_window.level.naming, None);
    // On its own group it is a field, and Enter keeps the name.
    app.graph_window.level.naming = Some(typed("Wear"));
    frame(&mut app, &ctx, vec![]);
    frame(&mut app, &ctx, vec![]);
    assert!(app.graph_window.level.naming.is_some());
    let enter = Event::Key {
        key: Key::Enter,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Modifiers::NONE,
    };
    frame(&mut app, &ctx, vec![enter]);
    assert_eq!(app.graph_window.level.naming, None);
    assert_eq!(view(&mut app, Some("group:Wear")).outputs, ["glo"]);
}
