//! The floating Tool Properties panel is Mini Properties (UIC-64/66; the
//! maintainer, 2026-12-24): Space shows and hides it in every tool bar
//! mode, with no tool it shows the item, and a preference stops it from
//! opening by itself.
use crate::tests::{draw, pointer};
use crate::*;
use egui::epaint::ClippedShape;

const SIZE: Vec2 = vec2(1440., 900.);

/// The Model layout with a box in it and the tool bar in `mode`.
fn app(mode: &str) -> (Operandi, Context) {
    let root = crate::layouts_tests::data_root();
    let ctx = Context::default();
    let mut a = crate::layouts_tests::launch(&root, &ctx);
    a.activate(Tool::Box);
    a.run(Command::Preview(Parameters {
        size: DVec3::splat(2.),
        ..Default::default()
    }));
    a.run(Command::Apply);
    a.run(Command::Drop);
    a.execute(&format!("operandi.toolbox.mode {mode}"));
    idle(&mut a, &ctx);
    (a, ctx)
}

fn idle(a: &mut Operandi, ctx: &Context) {
    for _ in 0..3 {
        draw(a, ctx, SIZE, vec![]);
    }
}

fn space(a: &mut Operandi, ctx: &Context) {
    for pressed in [true, false] {
        let event = Event::Key {
            key: Key::Space,
            physical_key: None,
            pressed,
            repeat: false,
            modifiers: Modifiers::NONE,
        };
        draw(a, ctx, SIZE, vec![event]);
    }
    idle(a, ctx);
}

fn click(a: &mut Operandi, ctx: &Context, at: Pos2) {
    draw(a, ctx, SIZE, vec![Event::PointerMoved(at)]);
    for down in [true, false] {
        draw(a, ctx, SIZE, vec![pointer(at, down, Modifiers::NONE)]);
    }
    idle(a, ctx);
}

/// The texts drawn inside `rect`.
fn texts(a: &mut Operandi, ctx: &Context, rect: Rect) -> Vec<String> {
    fn walk(shape: &Shape, rect: Rect, out: &mut Vec<String>) {
        match shape {
            Shape::Text(t) if rect.contains(t.pos) => out.push(t.galley.text().to_owned()),
            Shape::Vec(v) => v.iter().for_each(|s| walk(s, rect, out)),
            _ => {}
        }
    }
    let mut out = Vec::new();
    let shapes: Vec<ClippedShape> = draw(a, ctx, SIZE, vec![]).shapes;
    for s in &shapes {
        walk(&s.shape, rect, &mut out);
    }
    out
}

#[test]
fn space_hides_and_shows_the_panel_in_compact_and_collapsed() {
    for mode in ["compact", "collapsed"] {
        let (mut a, ctx) = app(mode);
        a.activate(Tool::Move);
        idle(&mut a, &ctx);
        let place = a.toolbar.popout_rect.expect("opens with the tool");
        space(&mut a, &ctx);
        assert_eq!(a.toolbar.popout_rect, None, "{mode}: Space hides it");
        assert!(a.editor.session.live.is_some(), "{mode}: the tool stays on");
        space(&mut a, &ctx);
        assert_eq!(a.toolbar.popout_rect, Some(place), "{mode}: same place");
        // It still goes with its tool, as before.
        a.run(Command::Drop);
        idle(&mut a, &ctx);
        assert_eq!(a.toolbar.popout_rect, None, "{mode}: gone with the tool");
        assert!(a.mini_properties.is_none(), "no second window");
    }
}

#[test]
fn hidden_by_space_it_comes_back_with_the_next_tool() {
    let (mut a, ctx) = app("compact");
    a.activate(Tool::Move);
    idle(&mut a, &ctx);
    space(&mut a, &ctx);
    idle(&mut a, &ctx);
    assert_eq!(a.toolbar.popout_rect, None, "stays hidden for this tool");
    a.activate(Tool::Rotate);
    idle(&mut a, &ctx);
    assert!(a.toolbar.popout_rect.is_some(), "back with the next one");
}

#[test]
fn in_open_space_shows_it_as_well_as_the_docked_panel() {
    let (mut a, ctx) = app("open");
    a.activate(Tool::Move);
    idle(&mut a, &ctx);
    assert_eq!(a.toolbar.popout_rect, None);
    let docked = a.toolbox_rects["Tool Properties"];
    space(&mut a, &ctx);
    let panel = a.toolbar.popout_rect.expect("Space opens it");
    assert!(a.viewport_rect.contains(panel.min), "over the view");
    assert!(!panel.intersects(docked), "{panel:?} {docked:?}");
    let floating = texts(&mut a, &ctx, panel);
    assert!(floating.iter().any(|t| t == "Move"), "{floating:?}");
    let column = Rect::from_min_max(docked.min, pos2(docked.right(), SIZE.y));
    let docked = texts(&mut a, &ctx, column);
    // Every row the docked panel has room for shows in the floating one.
    assert!(
        docked.iter().any(|t| t == "Move"),
        "still docked: {docked:?}"
    );
    // Dropping the tool leaves it open: only Space or its circle closes it.
    a.run(Command::Drop);
    idle(&mut a, &ctx);
    assert!(a.toolbar.popout_rect.is_some());
    space(&mut a, &ctx);
    assert_eq!(a.toolbar.popout_rect, None);
}

#[test]
fn with_no_tool_space_shows_the_item_under_its_name() {
    for mode in ["open", "compact", "collapsed"] {
        let (mut a, ctx) = app(mode);
        // Nothing picked: a component mode with no component selected.
        a.run(Command::Mode(Mode::Polygon));
        a.editor.scene.selection.faces.clear();
        let name = a.editor.scene.active().expect("the mesh").name.clone();
        space(&mut a, &ctx);
        let panel = a.toolbar.popout_rect.expect("Space opens it");
        let shown = texts(&mut a, &ctx, panel);
        assert_eq!(shown.first(), Some(&name), "{mode}: {shown:?}");
        assert!(shown.iter().any(|t| t == "Name"), "{mode}: {shown:?}");
        assert!(
            shown.iter().any(|t| t.starts_with("Item Transform")),
            "{mode}: {shown:?}"
        );
        space(&mut a, &ctx);
        assert_eq!(a.toolbar.popout_rect, None, "{mode}");
    }
}

#[test]
fn auto_show_off_leaves_it_to_space() {
    let (mut a, ctx) = app("compact");
    assert!(a.ui_preferences.auto_show_tool_properties, "on by default");
    a.execute("pref.value ui.auto_show_tool_properties false");
    assert!(!a.ui_preferences.auto_show_tool_properties, "{}", a.status);
    a.activate(Tool::Move);
    idle(&mut a, &ctx);
    assert_eq!(a.toolbar.popout_rect, None, "doesn't open by itself");
    space(&mut a, &ctx);
    assert!(a.toolbar.popout_rect.is_some());
    space(&mut a, &ctx);
    assert_eq!(a.toolbar.popout_rect, None);
}

#[test]
fn the_circle_drops_the_tool_only_when_the_panel_came_with_it() {
    let circle = |r: Rect| pos2(r.right() - 15., r.top() + 16.);
    let (mut a, ctx) = app("open");
    a.activate(Tool::Move);
    space(&mut a, &ctx);
    let panel = a.toolbar.popout_rect.unwrap();
    click(&mut a, &ctx, circle(panel));
    assert_eq!(a.toolbar.popout_rect, None);
    assert!(
        a.editor.session.live.is_some(),
        "Space opened it: tool stays"
    );
    let (mut a, ctx) = app("compact");
    a.activate(Tool::Move);
    idle(&mut a, &ctx);
    let panel = a.toolbar.popout_rect.unwrap();
    click(&mut a, &ctx, circle(panel));
    assert_eq!(a.toolbar.popout_rect, None);
    assert!(a.editor.session.live.is_none(), "as before");
}

/// Greg via Jason (2026-12-22), now for the floating panel: a field opened
/// for typing keeps the keyboard when the mouse moves over the view.
#[test]
fn a_field_in_it_keeps_typing_while_the_pointer_moves() {
    for mode in ["open", "compact"] {
        let (mut a, ctx) = app(mode);
        a.run(Command::Mode(Mode::Polygon));
        a.editor.scene.selection.faces = [0].into_iter().collect();
        a.activate(Tool::Move);
        idle(&mut a, &ctx);
        if mode == "open" {
            space(&mut a, &ctx);
        }
        let panel = a.toolbar.popout_rect.expect("shown");
        let field = a.field_rects["delta0"];
        assert!(panel.contains_rect(field), "{mode}: {field:?} {panel:?}");
        click(&mut a, &ctx, pos2(field.left() + 12., field.center().y));
        let typing = ctx.memory(|m| m.focused());
        assert!(typing.is_some(), "{mode}: open for typing");
        let off = a.viewport_rect.right_bottom() - vec2(200., 200.);
        assert!(!panel.contains(off));
        draw(&mut a, &ctx, SIZE, vec![Event::PointerMoved(off)]);
        idle(&mut a, &ctx);
        assert_eq!(ctx.memory(|m| m.focused()), typing, "{mode}: still typing");
    }
}

#[test]
fn its_background_is_slightly_see_through() {
    let solid = theme::popup_fill();
    let panel = crate::window_layout::floating_props::fill();
    assert!(panel.a() < solid.a() && panel.a() > 230, "{panel:?}");
}
