//! Groups on a Node Material's graph (NG-311g, NG-215, NG-217).
use super::super::material_canvas::tests::{app, frame, model, node as shown, on_screen};
use super::super::material_wires::tests::source;
use super::*;

use crate::node_canvas::events::{CanvasEvent, WireDrop};
use crate::node_canvas::geometry::Hits;
use crate::node_canvas::model::BoxId;
use eframe::egui::{Context, Event, Key, Modifiers, Pos2, pos2};
use operandi_core::Command;
use std::collections::BTreeMap;

fn steps(app: &Operandi) -> usize {
    app.editor.history.undo.len()
}

pub(in crate::rigging) fn select(app: &mut Operandi, nodes: &[&str]) {
    let shell = &mut app.graph_window.level.shell;
    shell.selected = nodes.iter().map(|k| (*k).to_owned()).collect();
}

fn selected(app: &Operandi) -> Vec<&str> {
    let keys = app.graph_window.level.shell.selected.iter();
    keys.map(String::as_str).collect()
}

fn text(app: &Operandi, id: u64) -> String {
    let graph = app.editor.scene.shader_tree.node_graphs.get(id).unwrap();
    graph.materialx.as_ref().unwrap().text.to_string()
}

fn places(app: &mut Operandi) -> BTreeMap<String, [f32; 2]> {
    let boxes = model(app).boxes.into_iter();
    let own = boxes.filter(|b| b.movable);
    own.map(|b| (b.id.0, [b.rect[0], b.rect[1]])).collect()
}

fn same_place(a: [f32; 2], b: [f32; 2]) -> bool {
    (a[0] - b[0]).abs() < 0.5 && (a[1] - b[1]).abs() < 0.5
}

/// Lets a wire from `from` go over `column`, on no port.
fn drop_on(app: &mut Operandi, column: &str, from: &PortRef, lifted: Option<&PortRef>) {
    app.graph_window.level.over = Some(column.to_owned());
    app.material_event(CanvasEvent::WireDropped {
        from: from.clone(),
        lifted: lifted.cloned(),
        drop: WireDrop::Empty,
    });
}

#[test]
fn ng215_grouping_is_one_step_and_moves_no_other_node() {
    let (mut app, id) = app();
    let (before, count, was) = (places(&mut app), steps(&app), text(&app, id));
    select(&mut app, &["free:Noise", "free:Mix"]);
    app.material_group();
    assert_eq!(selected(&app), ["group:Group"], "{}", app.status);
    assert_eq!(steps(&app), count + 1);
    let now = places(&mut app);
    for key in ["group:Wear", "free:Spare", "free:Surface"] {
        assert!(same_place(now[key], before[key]), "{key} moved");
    }
    assert!(!now.contains_key("free:Mix"));
    let fed = source(&mut app, "free:Surface.base_color");
    assert_eq!(fed.as_deref(), Some("group:Group.out"));
    app.run(Command::Undo);
    assert_eq!(text(&app, id), was);
}

#[test]
fn ungrouping_puts_the_nodes_back_where_they_were() {
    let (mut app, _) = app();
    let before = places(&mut app);
    select(&mut app, &["free:Noise", "free:Mix"]);
    app.material_group();
    let count = steps(&app);
    app.material_ungroup();
    assert_eq!(steps(&app), count + 1, "{}", app.status);
    assert_eq!(selected(&app), ["free:Mix", "free:Noise"]);
    for (key, at) in places(&mut app) {
        assert!(
            same_place(at, before[&key]),
            "{key}: {at:?} {:?}",
            before[&key]
        );
    }
    let fed = source(&mut app, "free:Surface.base_color");
    assert_eq!(fed.as_deref(), Some("free:Mix.out"));
}

#[test]
fn what_cant_be_grouped_says_why_and_changes_nothing() {
    let (mut app, id) = app();
    let (count, was) = (steps(&app), text(&app, id));
    for (nodes, why) in [
        (&["free:Mix"][..], FEW),
        (
            &["group:Wear", "free:Mix"],
            "MaterialX has no groups inside groups: ungroup Wear first",
        ),
        (
            &["free:Surface", "free:Mix"],
            "Surface stays outside groups, where every renderer looks for it",
        ),
    ] {
        select(&mut app, nodes);
        app.material_group();
        assert_eq!(app.status, why);
    }
    select(&mut app, &["free:Mix"]);
    app.material_ungroup();
    assert_eq!(app.status, NO_GROUP);
    assert_eq!((steps(&app), text(&app, id)), (count, was));
}

#[test]
fn ng217_a_wire_on_a_column_makes_a_port() {
    let (mut app, _) = app();
    app.material_go_in("group:Wear");
    let count = steps(&app);
    let input = PortRef::new("free:Half", "in2", Side::Input);
    drop_on(&mut app, "level:input", &input, None);
    let fed = source(&mut app, "free:Half.in2");
    assert_eq!(fed.as_deref(), Some("level:input.in2"), "{}", app.status);
    let output = PortRef::new("free:Half", "out", Side::Output);
    drop_on(&mut app, "level:output", &output, None);
    let fed = source(&mut app, "level:output.out");
    assert_eq!(fed.as_deref(), Some("free:Half.out"), "{}", app.status);
    assert_eq!(steps(&app), count + 2);
    // The wrong column says so.
    drop_on(&mut app, "level:input", &output, None);
    assert_eq!(app.status, "This wire goes on the right column");
    assert_eq!(steps(&app), count + 2);
    // The new input keeps the value its node had.
    app.graph_window.inside.clear();
    let level = app.material_level().unwrap();
    let wear = node(&level, "group:Wear").unwrap();
    let port = operandi_core::nodes::graph_model::PortRef::new(wear.key.clone(), "in2");
    assert_eq!(level.values[&port].text, "0.5");
}

#[test]
fn a_wire_moved_onto_a_column_leaves_its_input() {
    let (mut app, _) = app();
    app.material_go_in("group:Wear");
    let (from, lifted) = (
        PortRef::new("free:Half", "out", Side::Output),
        PortRef::new("level:output", "rough", Side::Input),
    );
    drop_on(&mut app, "level:output", &from, Some(&lifted));
    assert_eq!(
        source(&mut app, "level:output.rough"),
        None,
        "{}",
        app.status
    );
    let fed = source(&mut app, "level:output.out");
    assert_eq!(fed.as_deref(), Some("free:Half.out"));
}

#[test]
fn the_group_gone_into_stays_open_when_others_come_and_go() {
    let (mut app, id) = app();
    app.material_go_in("group:Wear");
    let here = |app: &mut Operandi| {
        let level = app.material_level().unwrap();
        (level.name.clone(), app.graph_window.inside.clone())
    };
    let (_, first) = here(&mut app);
    select(&mut app, &["free:Half"]);
    // Another group is read before this one, and this one renumbered.
    app.execute(&format!(
        "operandi.graph.group level:mtlx:{id} nodes:{{free:Noise,free:Mix}} name:Paint"
    ));
    let (name, now) = here(&mut app);
    assert_eq!(name, "Wear", "{}", app.status);
    assert_ne!(now, first, "the sample no longer renumbers it");
    assert_eq!(selected(&app), ["free:Half"]);
    app.execute(&format!(
        "operandi.graph.groupRename level:mtlx:{id} group:group:Wear name:Worn"
    ));
    assert_eq!(here(&mut app).0, "Worn", "{}", app.status);
    app.execute(&format!(
        "operandi.graph.ungroup level:mtlx:{id} group:group:Worn"
    ));
    assert_eq!(here(&mut app).1, [], "{}", app.status);
}

#[test]
fn the_keys_and_the_menu_group_and_ungroup() {
    let (mut app, _) = app();
    let ctx = Context::default();
    frame(&mut app, &ctx, vec![]);
    let mix = shown(&model(&mut app), "free:Mix").page_rect().center();
    let at = on_screen(&app, mix);
    select(&mut app, &["free:Noise", "free:Mix"]);
    let press = |modifiers: Modifiers| {
        vec![
            Event::PointerMoved(at),
            Event::Key {
                key: Key::G,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers,
            },
        ]
    };
    frame(&mut app, &ctx, vec![Event::PointerMoved(at)]);
    let raw = |app: &mut Operandi, modifiers| {
        let raw = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                Pos2::ZERO,
                egui::vec2(1200., 700.),
            )),
            modifiers,
            events: press(modifiers),
            ..Default::default()
        };
        let _ = ctx.run(raw, |ctx| {
            egui::CentralPanel::default()
                .frame(egui::Frame::NONE)
                .show(ctx, |ui| app.material_level_body(ui));
        });
    };
    raw(&mut app, Modifiers::COMMAND);
    assert_eq!(selected(&app), ["group:Group"], "{}", app.status);
    raw(&mut app, Modifiers::COMMAND | Modifiers::SHIFT);
    assert_eq!(selected(&app), ["free:Mix", "free:Noise"], "{}", app.status);

    // A right-click outside the selection is about that node alone.
    let click = |app: &mut Operandi, key: &str| {
        app.material_event(CanvasEvent::ContextMenu {
            hits: Hits {
                node: Some(BoxId::new(key)),
                ..Hits::default()
            },
            page: Pos2::ZERO,
            screen: pos2(300., 300.),
        });
    };
    click(&mut app, "free:Mix");
    assert_eq!(selected(&app), ["free:Mix", "free:Noise"]);
    click(&mut app, "group:Wear");
    assert_eq!(selected(&app), ["group:Wear"]);
    frame(&mut app, &ctx, vec![]);
    assert!(app.graph_window.level.menu.is_some());
}
