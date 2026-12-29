//! What scripts read from the window (window_query.rs).
use crate::Operandi;
use eframe::egui::{Pos2, Rect, vec2};
use operandi_core::Mode;
use serde_json::{Value, json};

fn ask(app: &Operandi, line: &str) -> Result<Value, String> {
    app.window_query(line).expect("a window query")
}

/// The box app with its one view 800 by 600 points, away from the corner.
fn app() -> Operandi {
    let mut app = crate::tests::box_app();
    app.viewport_rect = Rect::from_min_size(Pos2::new(50., 20.), vec2(800., 600.));
    app
}

#[test]
fn the_views_are_listed_with_their_eyes() {
    let app = app();
    let views = ask(&app, "operandi.view.list").unwrap();
    let views = views.as_array().unwrap();
    assert_eq!(views.len(), 1);
    assert_eq!(views[0]["active"], true);
    assert_eq!(views[0]["id"], app.active_view);
    assert_eq!(views[0]["size"], json!([800., 600.]));
    assert_eq!(views[0]["style"], app.display.menu_label());
}

#[test]
fn a_pick_gives_the_polygon_under_the_point() {
    let mut app = app();
    app.editor.scene.selection.mode = Mode::Polygon;
    let middle = ask(&app, "operandi.view.pick x:400 y:300").unwrap();
    let id = app.editor.scene.selection.item.unwrap();
    assert_eq!(middle["hit"]["item"], id);
    assert!(middle["hit"]["face"].is_number(), "{middle}");
    let corner = ask(&app, "operandi.view.pick x:1 y:1").unwrap();
    assert_eq!(corner["hit"], Value::Null);
    assert_eq!(ask(&app, "operandi.view.pick x:900 y:1"), Ok(Value::Null));

    // Items mode picks what is drawn: the item, without a polygon number.
    app.editor.scene.selection.mode = Mode::Item;
    let item = ask(&app, "operandi.view.pick x:400 y:300").unwrap();
    assert_eq!(item["hit"]["item"], id);
    assert_eq!(item["hit"]["face"], Value::Null);
}

#[test]
fn a_pick_without_a_point_uses_the_pointer() {
    let mut app = app();
    assert_eq!(ask(&app, "operandi.view.pick"), Ok(Value::Null));
    app.nav_pointer = Some(app.viewport_rect.center());
    let pointer = ask(&app, "operandi.view.pick").unwrap();
    assert_eq!(
        pointer,
        ask(&app, "operandi.view.pick x:400 y:300").unwrap()
    );
    app.nav_pointer = Some(Pos2::ZERO);
    assert_eq!(ask(&app, "operandi.view.pick"), Ok(Value::Null));

    for bad in ["x:4", "x:a y:1", "view:99"] {
        assert!(ask(&app, &format!("operandi.view.pick {bad}")).is_err());
    }
}

#[test]
fn snapping_reads_the_targets_in_use() {
    let mut app = app();
    assert_eq!(ask(&app, "operandi.snapping.query").unwrap()["on"], false);
    app.snapping.enabled = true;
    let s = ask(&app, "operandi.snapping.query").unwrap();
    assert_eq!(s["on"], true);
    assert_eq!(s["targets"], json!(app.snap_targets()));
}

/// The answer is the one the command's button shows.
#[test]
fn a_command_says_whether_it_can_run() {
    let app = app();
    for line in ["app.undo", "Cube", "poly.flip"] {
        let state = app.line_state(line).unwrap();
        let read = ask(&app, &format!("operandi.command.state line:{{{line}}}")).unwrap();
        assert_eq!(read["enabled"], state.unavailable.is_none(), "{line}");
        assert_eq!(read["reason"], json!(state.unavailable), "{line}");
        assert_eq!(read["lit"], state.on, "{line}");
    }
    assert!(ask(&app, "operandi.command.state line:no.such").is_err());
}

/// A preference reads in the units `pref.value` takes, whichever of its
/// three kinds of name it has.
#[test]
fn a_preference_and_the_layout_are_read() {
    let mut app = app();
    let read = |app: &Operandi, name: &str| ask(app, &format!("operandi.pref.query name:{name}"));
    app.execute("pref.value updates.channel Test");
    assert_eq!(read(&app, "updates.channel"), Ok(json!("Test")));
    app.execute("pref.value display.topology_opacity 0.75");
    assert_eq!(read(&app, "Display.Topology_Opacity"), Ok(json!(0.75)));
    app.execute("pref.value ui.toolbar_scroll_bars true");
    assert_eq!(read(&app, "ui.toolbar_scroll_bars"), Ok(json!(true)));
    // Stored as 0 to 100, read as a fraction.
    app.execute("pref.value selection.selection_fill_opacity 50%");
    let opacity = read(&app, "selection.selection_fill_opacity");
    assert_eq!(opacity, Ok(json!(0.5)));
    let color = crate::theme::COLORS[0].key;
    let hex = read(&app, &format!("color.{color}")).unwrap();
    assert!(hex.as_str().unwrap().starts_with('#'), "{hex}");
    assert!(read(&app, "weather").is_err());
    assert!(read(&app, "display.weather").is_err());

    let layout = ask(&app, "operandi.layout.query").unwrap();
    assert_eq!(layout["name"], json!(app.layouts.current));
    let names = layout["names"].as_array().unwrap();
    assert!(names.contains(&layout["name"]));
}
