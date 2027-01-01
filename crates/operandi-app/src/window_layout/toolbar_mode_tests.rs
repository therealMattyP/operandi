//! The three-mode tool bar, step 1 (TMB-01..08, TMB-21, TMB-22, TMB-28,
//! TMB-29): Open and Compact, the hover strip on the viewport side, and
//! the top row of tabs gone.
use crate::tests::draw;
use crate::toolbar_mode::ToolbarMode;
use crate::toolbox::Category;
use crate::*;
use operandi_layout::{Pane, WindowLayout};

const SIZE: Vec2 = vec2(1440., 900.);

/// The shipped Model layout in a fresh data folder.
fn model() -> (Operandi, Context) {
    let root = crate::layouts_tests::data_root();
    let ctx = Context::default();
    let mut a = crate::layouts_tests::launch(&root, &ctx);
    // A box to transform (as tests::box_app makes).
    a.activate(Tool::Box);
    a.run(Command::Preview(Parameters {
        size: DVec3::splat(2.),
        ..Default::default()
    }));
    a.run(Command::Apply);
    a.run(Command::Drop);
    idle(&mut a, &ctx);
    (a, ctx)
}

fn idle(a: &mut Operandi, ctx: &Context) {
    for _ in 0..3 {
        draw(a, ctx, SIZE, vec![]);
    }
}

fn leaf(a: &Operandi, pane: Pane) -> Rect {
    let tiles = &a.views.main.tiles;
    tiles.rect(tiles.find_pane(&pane).unwrap()).unwrap()
}

fn hover(a: &mut Operandi, ctx: &Context, at: Pos2) {
    draw(a, ctx, SIZE, vec![Event::PointerMoved(at)]);
}

#[test]
fn the_model_layout_has_no_top_row_of_tabs_and_the_strip_sits_on_the_viewport_side() {
    // TMB-02: the row of tabs along the top is gone; the toolbox's own
    // vertical strip replaces it, on the viewport side of the tools,
    // inside the bar (Sylvain, 2026-12-02).
    let (a, _ctx) = model();
    assert!(!a.views.panes().contains(&Pane::ToolTabs));
    assert_eq!(a.layouts.tool_tabs_horizontal, None);
    assert_eq!(
        a.toolbar_mode(),
        ToolbarMode::Open,
        "TMB-01: Open is the default"
    );
    let tools = leaf(&a, Pane::Toolbox);
    let create = a.toolbox_rects["Category Main"];
    let select = a.toolbox_rects["Category Select"];
    assert!(
        tools.expand(0.01).contains_rect(create),
        "{create:?} inside {tools:?}"
    );
    assert!(create.right() > tools.right() - crate::toolbar_mode::INNER_STRIP_WIDTH - 0.5);
    assert_eq!(create.left(), select.left());
    assert!(create.bottom() < select.top());
}

#[test]
fn a_layout_with_the_tabs_docked_on_their_own_opens_with_them_inside() {
    // Sylvain, 2026-12-02: the tabs are part of the Toolbox; a file that
    // docked them as a strip of their own (UI build mode) opens with them
    // inside the bar, and the bar's sizing works again.
    let mut old: serde_json::Value =
        serde_json::from_str(include_str!("../../assets/layouts/model.json")).unwrap();
    let frame = old["frame"].take();
    old["frame"] = serde_json::json!({
        "type": "split",
        "dir": "row",
        "children": [
            { "fraction": 0.97, "frame": frame },
            {
                "fraction": 0.03,
                "frame": {
                    "type": "dock_panel",
                    "pane": "tool_tabs",
                    "frame": {
                        "type": "panel",
                        "kind": "Tool Tabs",
                        "settings": { "horizontal": false }
                    }
                }
            }
        ]
    });
    let doc = WindowLayout::from_json(&old.to_string()).expect("the layout reads");
    let (mut a, ctx) = model();
    a.apply_layout_doc(&doc).unwrap();
    idle(&mut a, &ctx);
    assert!(!a.views.panes().contains(&Pane::ToolTabs));
    assert_eq!(a.layouts.tool_tabs_horizontal, None);
    let tools = leaf(&a, Pane::Toolbox);
    assert!(
        tools
            .expand(0.5)
            .contains_rect(a.toolbox_rects["Category Main"])
    );
    assert!(
        crate::toolbar_mode::bar_column(&a.views.main).is_some(),
        "the bar sizes again"
    );
}

#[test]
fn an_old_layout_with_the_row_of_tabs_opens_with_the_strip_instead() {
    // TMB-02, TMB-22: files saved before (the shipped Model had the row).
    let mut old: serde_json::Value =
        serde_json::from_str(include_str!("../../assets/layouts/model.json")).unwrap();
    let frame = old["frame"].take();
    old["frame"] = serde_json::json!({
        "type": "split",
        "dir": "column",
        "children": [
            {
                "fraction": 0.05,
                "frame": {
                    "type": "dock_panel",
                    "pane": "tool_tabs",
                    "frame": {
                        "type": "panel",
                        "kind": "Tool Tabs",
                        "settings": { "horizontal": true }
                    }
                }
            },
            { "fraction": 0.95, "frame": frame }
        ]
    });
    let doc = WindowLayout::from_json(&old.to_string()).expect("the old layout reads");
    let (mut a, ctx) = model();
    a.apply_layout_doc(&doc).unwrap();
    idle(&mut a, &ctx);
    assert!(!a.views.panes().contains(&Pane::ToolTabs));
    assert_eq!(a.layouts.tool_tabs_horizontal, None);
    assert_eq!(a.toolbar_mode(), ToolbarMode::Open);
    assert!(a.toolbox_rects.contains_key("Category Main"));
}

#[test]
fn compact_is_one_column_of_icons_with_tool_properties_beside_it() {
    let (mut a, ctx) = model();
    let open_tools = leaf(&a, Pane::Toolbox);
    let open_props = leaf(&a, Pane::ToolProperties);
    assert!(
        a.toolbox_rects.contains_key("Move"),
        "TMB-28: Open has the Transform row"
    );
    a.execute("operandi.toolbox.mode compact");
    assert_eq!(a.toolbar_mode(), ToolbarMode::Compact, "{}", a.status);
    assert!(a.line_state("operandi.toolbox.mode compact").unwrap().on);
    assert!(!a.line_state("operandi.toolbox.mode open").unwrap().on);
    idle(&mut a, &ctx);
    // TMB-28: the Transform row and Mesh Cleanup / New Mesh are Open's.
    for key in [
        "Transform",
        "Move",
        "Rotate",
        "Scale",
        "Mesh Cleanup",
        "New Mesh",
    ] {
        assert!(!a.toolbox_rects.contains_key(key), "{key} shows in Compact");
    }
    // Jason, 2026-11-28: the bar is its icon column only and the view
    // gets the room; with no tool active, no Tool Properties.
    let tools = leaf(&a, Pane::Toolbox);
    let view = leaf(&a, Pane::Viewport(a.active_view));
    assert!(
        (tools.width()
            - (crate::toolbar_mode::compact_width() + crate::toolbar_mode::INNER_STRIP_WIDTH))
            .abs()
            < 1.5,
        "{tools:?}"
    );
    assert_eq!(tools.top(), open_tools.top());
    assert_eq!(tools.bottom(), open_props.bottom(), "the bar's full height");
    assert!(view.left() < open_tools.right());
    assert!(a.toolbar.popout_rect.is_none());
    // TMB-04: one icon wide, never two buttons on a row. The icon column
    // is the bar less its tab strip.
    let icons = a.toolbox_rects[crate::tool_tab_cycle::DRAWER].expand2(vec2(0.5, 0.));
    let buttons: Vec<Rect> = a
        .form_rects
        .values()
        .copied()
        .filter(|r| icons.contains_rect(*r))
        .collect();
    assert!(buttons.len() > 5, "{} buttons", buttons.len());
    for (i, r) in buttons.iter().enumerate() {
        assert!(
            r.width() <= crate::toolbox::cell_height() + 0.5,
            "{r:?} in {icons:?}, {tools:?}"
        );
        for other in &buttons[i + 1..] {
            assert!(
                r == other || !r.y_range().intersects(other.y_range()) || r.left() == other.left(),
                "two buttons side by side: {r:?} {other:?}"
            );
        }
    }
    // The strip sits between the icons and the view, inside the bar.
    let create = a.toolbox_rects["Category Main"];
    assert!(create.left() >= icons.right() && create.right() <= tools.right() + 0.5);
    // A tool opens Tool Properties as a popover beside the icons, as wide
    // as the bar in Open, over the view; it never moves the strip or the
    // view, and stays until the tool is dropped.
    let strip = a.toolbar.strip_rect;
    a.activate(Tool::Move);
    idle(&mut a, &ctx);
    let popout = a.toolbar.popout_rect.expect("Tool Properties pops out");
    assert!(popout.left() >= tools.right());
    assert!(
        (popout.width() - open_tools.width()).abs() < 1.5,
        "{popout:?}"
    );
    assert_eq!(
        leaf(&a, Pane::Viewport(a.active_view)),
        view,
        "the view stays"
    );
    assert_eq!(a.toolbar.strip_rect, strip, "the strip stays");
    for _ in 0..20 {
        hover(&mut a, &ctx, view.center());
    }
    assert!(a.toolbar.popout_rect.is_some(), "no roll-off");
    // Its title strip drags it; it comes back where it was left.
    let grab = popout.center_top() + vec2(-30., 12.);
    let to = grab + vec2(300., 120.);
    draw(&mut a, &ctx, SIZE, vec![Event::PointerMoved(grab)]);
    draw(
        &mut a,
        &ctx,
        SIZE,
        vec![crate::tests::pointer(grab, true, Modifiers::NONE)],
    );
    for step in 1..=6 {
        hover(&mut a, &ctx, grab.lerp(to, step as f32 / 6.));
    }
    draw(
        &mut a,
        &ctx,
        SIZE,
        vec![crate::tests::pointer(to, false, Modifiers::NONE)],
    );
    idle(&mut a, &ctx);
    let moved = a.toolbar.popout_rect.unwrap();
    assert!(
        (moved.min - (popout.min + vec2(300., 120.))).length() < 2.,
        "{moved:?}"
    );
    assert_eq!(
        a.editor.session.live.as_ref().map(|l| l.tool),
        Some(Tool::Move)
    );
    a.run(Command::Drop);
    idle(&mut a, &ctx);
    assert!(a.toolbar.popout_rect.is_none(), "gone with the tool");
    a.activate(Tool::Rotate);
    idle(&mut a, &ctx);
    assert_eq!(
        a.toolbar.popout_rect.map(|r| r.min),
        Some(moved.min),
        "remembered"
    );
}

#[test]
fn compact_keeps_the_order_and_groups_of_open() {
    // TMB-03: the same buttons, top to bottom in the same order.
    let (mut a, ctx) = model();
    a.category = Category::Duplicate;
    idle(&mut a, &ctx);
    let order = |a: &Operandi| {
        let tools = leaf(a, Pane::Toolbox);
        let mut lines: Vec<(f32, f32, String)> = a
            .form_rects
            .iter()
            .filter(|(_, r)| tools.contains_rect(**r))
            .map(|(k, r)| (r.top(), r.left(), k.clone()))
            .collect();
        lines.sort_by(|x, y| x.partial_cmp(y).unwrap());
        lines.into_iter().map(|(_, _, k)| k).collect::<Vec<_>>()
    };
    let open = order(&a);
    a.execute("operandi.toolbox.mode compact");
    idle(&mut a, &ctx);
    let compact = order(&a);
    // Open's drawer is shorter (the Transform row above it): what it
    // shows comes first in Compact, in the same order.
    assert!(open.len() > 5);
    assert_eq!(compact[..open.len()], open[..]);
}

#[test]
fn switching_modes_keeps_the_tool_and_tab_and_puts_open_back_as_it_was() {
    // TMB-05; the saved split never changes (TMB-21).
    let (mut a, ctx) = model();
    a.category = Category::Polygon;
    a.activate(Tool::Move);
    idle(&mut a, &ctx);
    let before = a.capture_layout().unwrap();
    let tools = leaf(&a, Pane::Toolbox);
    let items_before = leaf(&a, Pane::Items);
    let view_before = leaf(&a, Pane::Viewport(a.active_view));
    a.execute("operandi.toolbox.mode compact");
    idle(&mut a, &ctx);
    assert_eq!(a.category, Category::Polygon);
    assert_eq!(
        a.editor.session.live.as_ref().map(|l| l.tool),
        Some(Tool::Move)
    );
    // Bare steps on: Compact, Collapsed, then back to Open.
    a.execute("operandi.toolbox.mode");
    idle(&mut a, &ctx);
    assert_eq!(a.toolbar_mode(), ToolbarMode::Collapsed);
    assert_eq!(a.category, Category::Polygon);
    assert_eq!(
        a.editor.session.live.as_ref().map(|l| l.tool),
        Some(Tool::Move)
    );
    a.execute("operandi.toolbox.mode");
    idle(&mut a, &ctx);
    assert_eq!(a.toolbar_mode(), ToolbarMode::Open, "bare wraps to Open");
    assert_eq!(a.category, Category::Polygon);
    assert_eq!(
        a.editor.session.live.as_ref().map(|l| l.tool),
        Some(Tool::Move)
    );
    let back = leaf(&a, Pane::Toolbox);
    assert!(
        (back.min - tools.min).length() < 0.5 && (back.max - tools.max).length() < 0.5,
        "{back:?}"
    );
    // The other panels come back too (shares are rewritten as widths,
    // so compare sizes).
    let _ = before;
    for (pane, was) in [
        (Pane::Items, items_before),
        (Pane::Viewport(a.active_view), view_before),
    ] {
        let r = leaf(&a, pane);
        assert!(
            (r.width() - was.width()).abs() < 1.,
            "{pane:?} {r:?} vs {was:?}"
        );
    }
    a.execute("operandi.toolbox.mode sideways");
    assert_eq!(a.toolbar_mode(), ToolbarMode::Open);
    assert!(
        a.status.contains("open, compact or collapsed"),
        "{}",
        a.status
    );
}

#[test]
fn transform_keys_work_in_compact() {
    // TMB-28: the Transform row hides; its keys don't.
    let (mut a, ctx) = model();
    a.execute("operandi.toolbox.mode compact");
    idle(&mut a, &ctx);
    assert_eq!(a.bindings.get("Move").map(String::as_str), Some("W"));
    let view = leaf(&a, Pane::Viewport(a.active_view)).center();
    hover(&mut a, &ctx, view);
    draw(&mut a, &ctx, SIZE, vec![crate::tests::key(Key::W)]);
    assert_eq!(
        a.editor.session.live.as_ref().map(|l| l.tool),
        Some(Tool::Move)
    );
}

#[test]
fn the_mode_is_saved_with_the_layout_and_old_files_open_in_open() {
    // TMB-21, TMB-22, TMB-24.
    let (mut a, ctx) = model();
    a.execute("operandi.toolbox.mode compact");
    idle(&mut a, &ctx);
    let saved = a.capture_layout().unwrap();
    assert_eq!(saved.toolbar_mode.as_deref(), Some("compact"));
    let text = saved.to_json();
    let (mut b, ctx2) = model();
    b.apply_layout_doc(&WindowLayout::from_json(&text).unwrap())
        .unwrap();
    idle(&mut b, &ctx2);
    assert_eq!(b.toolbar_mode(), ToolbarMode::Compact);
    assert!(saved.same_as(&b.capture_layout().unwrap()));
    let mut old = saved.clone();
    old.toolbar_mode = None;
    b.apply_layout_doc(&old).unwrap();
    assert_eq!(b.toolbar_mode(), ToolbarMode::Open);
    // Open writes nothing, so files stay as they were.
    let open = b.capture_layout().unwrap();
    assert_eq!(open.toolbar_mode, None);
    assert!(!open.to_json().contains("toolbar_mode"));
    let _ = ctx;
}

#[test]
fn the_tabs_sit_inside_the_bar_beside_the_tools_only() {
    // TMB-06 (Sylvain, 2026-12-02): the strip is part of the tool bar,
    // down the right of the tools it switches, always showing; Tool
    // Properties below keeps the bar's full width.
    let (mut a, ctx) = model();
    let tools = leaf(&a, Pane::Toolbox);
    let view = leaf(&a, Pane::Viewport(a.active_view));
    let far = view.center();
    for _ in 0..40 {
        hover(&mut a, &ctx, far);
    }
    let strip = a.toolbar.strip_rect.expect("shown with the pointer away");
    assert!(
        (strip.right() - tools.right()).abs() < 1.5,
        "flush with the bar's edge"
    );
    assert!(
        tools.contains_rect(strip),
        "inside the bar, not over the view"
    );
    let drawer = a.toolbox_rects[crate::tool_tab_cycle::DRAWER];
    assert!(
        drawer.right() <= strip.left() + 0.5,
        "the tools end at the tabs"
    );
    assert!(
        (strip.bottom() - drawer.bottom()).abs() < 0.5,
        "only as tall as the tools"
    );
    let props = a.toolbox_rects["Tool Properties"];
    assert!(
        props.top() >= strip.bottom(),
        "Tool Properties is below the tabs"
    );
    assert!(
        props.right() > strip.left(),
        "and runs under them, full width"
    );
    // TMB-13: the bar's grip runs down its whole right edge.
    let edge = a.toolbox_rects["Tool bar grip"];
    assert!(
        edge.top() <= drawer.top() && edge.bottom() >= props.bottom() - 0.5,
        "{edge:?} {drawer:?} {props:?} {tools:?}"
    );
    // A tab click changes the tab only.
    let tab = a.toolbox_rects["Category Polygon"];
    let scene = a.editor.scene.clone();
    for pressed in [true, false] {
        draw(
            &mut a,
            &ctx,
            SIZE,
            vec![crate::tests::pointer(
                tab.center(),
                pressed,
                Modifiers::NONE,
            )],
        );
    }
    assert_eq!(a.category, Category::Polygon);
    assert_eq!(a.editor.scene, scene);
    assert_eq!(leaf(&a, Pane::Viewport(a.active_view)), view);
}

#[test]
fn compact_makes_room_for_the_tabs_beside_its_icons() {
    // TMB-04, TMB-06: Compact's column is its icons plus the strip.
    let (mut a, ctx) = model();
    a.execute("operandi.toolbox.mode compact");
    for _ in 0..4 {
        idle(&mut a, &ctx);
    }
    let tools = leaf(&a, Pane::Toolbox);
    let strip = a.toolbar.strip_rect.expect("Compact shows the tabs");
    assert!((strip.right() - tools.right()).abs() < 1.5);
    assert!(tools.contains_rect(strip));
    let drawer = a.toolbox_rects[crate::tool_tab_cycle::DRAWER];
    assert!(drawer.right() <= strip.left() + 0.5);
    assert!(
        drawer.width()
            >= crate::toolbar_mode::compact_width() - 2. * crate::toolbox::DOCK_PANEL_INSET - 0.5,
        "the icons keep their cell"
    );
}

#[test]
fn the_test_bridge_switches_the_mode_and_the_tab() {
    // TMB-27: the mode and the shown tab are drivable from the bridge.
    let (mut a, ctx) = model();
    let call = |a: &mut Operandi, line: &str| {
        let request = serde_json::json!({"jsonrpc": "2.0", "id": 9, "method": "tools/call",
            "params": {"name": "app_command", "arguments": {"line": line}}})
        .to_string();
        let answer = a.mcp_answer(&request).expect("an answer");
        assert_ne!(
            answer["result"]["isError"],
            serde_json::json!(true),
            "{answer}"
        );
    };
    call(&mut a, "operandi.toolbox.mode compact");
    assert_eq!(a.toolbar_mode(), ToolbarMode::Compact);
    call(&mut a, "operandi.toolbox.tab polygon");
    assert_eq!(a.category, Category::Polygon);
    call(&mut a, "operandi.toolbox.mode open");
    idle(&mut a, &ctx);
    assert_eq!(a.toolbar_mode(), ToolbarMode::Open);
    assert_eq!(a.category, Category::Polygon);
}

#[test]
fn compact_scrolls_by_dragging_the_column_without_a_scroll_bar() {
    // Jason, 2026-11-28: no scroll bar beside the icons; the wheel or a
    // drag up and down the column scrolls it, and a drag runs no tool.
    let (mut a, ctx) = model();
    a.category = Category::Polygon;
    a.execute("operandi.toolbox.mode compact");
    idle(&mut a, &ctx);
    let tools = leaf(&a, Pane::Toolbox);
    let first = |a: &Operandi| {
        a.form_rects
            .values()
            .filter(|r| tools.contains_rect(**r))
            .map(|r| r.top())
            .fold(f32::INFINITY, f32::min)
    };
    let before = first(&a);
    let live = a.editor.session.live.as_ref().map(|l| l.tool);
    let from = pos2(tools.center().x, tools.bottom() - 60.);
    let to = from - vec2(0., 200.);
    draw(&mut a, &ctx, SIZE, vec![Event::PointerMoved(from)]);
    draw(
        &mut a,
        &ctx,
        SIZE,
        vec![crate::tests::pointer(from, true, Modifiers::NONE)],
    );
    for step in 1..=6 {
        draw(
            &mut a,
            &ctx,
            SIZE,
            vec![Event::PointerMoved(from.lerp(to, step as f32 / 6.))],
        );
    }
    draw(
        &mut a,
        &ctx,
        SIZE,
        vec![crate::tests::pointer(to, false, Modifiers::NONE)],
    );
    idle(&mut a, &ctx);
    let after = a
        .form_rects
        .values()
        .map(|r| r.top())
        .fold(f32::INFINITY, f32::min);
    assert!(after < before - 50., "scrolled up: {before} -> {after}");
    assert_eq!(a.editor.session.live.as_ref().map(|l| l.tool), live);
}

#[test]
fn arrows_show_more_tools_above_or_below_and_scroll_a_page() {
    // Jason, 2026-11-28: no scroll bar in either mode; a small arrow at
    // the top or bottom says there is more that way.
    let (mut a, ctx) = model();
    a.category = Category::Deform;
    idle(&mut a, &ctx);
    assert!(
        a.toolbox_rects.contains_key("Scroll tools down"),
        "a long tab"
    );
    assert!(
        !a.toolbox_rects.contains_key("Scroll tools up"),
        "at the top"
    );
    let down = a.toolbox_rects["Scroll tools down"].center();
    let first = |a: &Operandi| {
        a.form_rects
            .values()
            .map(|r| r.top())
            .fold(f32::INFINITY, f32::min)
    };
    let before = first(&a);
    a.toolbox_rects.clear();
    for pressed in [true, false] {
        draw(
            &mut a,
            &ctx,
            SIZE,
            vec![crate::tests::pointer(down, pressed, Modifiers::NONE)],
        );
    }
    a.toolbox_rects.clear();
    idle(&mut a, &ctx);
    assert!(first(&a) < before - 50., "scrolled a page");
    assert!(a.toolbox_rects.contains_key("Scroll tools up"));
}

#[test]
fn the_popover_keeps_its_own_size_and_its_grip_resizes_it() {
    // Jason, 2026-11-28: resizable on its own, never with the window.
    let (mut a, ctx) = model();
    a.execute("operandi.toolbox.mode compact");
    a.activate(Tool::Move);
    idle(&mut a, &ctx);
    let size = a.toolbar.popout_rect.expect("shown").size();
    for _ in 0..3 {
        draw(&mut a, &ctx, vec2(1200., 760.), vec![]);
    }
    assert_eq!(
        a.toolbar.popout_rect.unwrap().size(),
        size,
        "the window doesn't resize it"
    );
    let grip = a.toolbox_rects["Tool Properties popover grip"].center();
    let to = grip + vec2(60., 40.);
    let at = |p| vec![crate::tests::pointer(p, true, Modifiers::NONE)];
    draw(
        &mut a,
        &ctx,
        vec2(1200., 760.),
        vec![Event::PointerMoved(grip)],
    );
    draw(&mut a, &ctx, vec2(1200., 760.), at(grip));
    for step in 1..=6 {
        draw(
            &mut a,
            &ctx,
            vec2(1200., 760.),
            vec![Event::PointerMoved(grip.lerp(to, step as f32 / 6.))],
        );
    }
    draw(
        &mut a,
        &ctx,
        vec2(1200., 760.),
        vec![crate::tests::pointer(to, false, Modifiers::NONE)],
    );
    for _ in 0..2 {
        draw(&mut a, &ctx, vec2(1200., 760.), vec![]);
    }
    let now = a.toolbar.popout_rect.unwrap().size();
    assert!(
        (now - (size + vec2(60., 40.))).length() < 2.,
        "{size:?} -> {now:?}"
    );
}

/// The toolbox buttons with no icon, which Compact draws as initials
/// until the icon studio renders theirs (Jason, 2026-11-29). Writes a
/// Markdown list to `OPERANDI_ICONS_NEEDED`:
/// `OPERANDI_ICONS_NEEDED=/tmp/icons.md cargo test -p operandi-app icons_needed -- --ignored`
#[test]
#[ignore = "writes the icons-needed list; run by hand"]
fn icons_needed() {
    use crate::form::command_form::{self as cf, Control, Item};
    use crate::toolbox::{Category, ToolSet};
    let a = crate::tests::box_app();
    let mut seen = std::collections::BTreeSet::new();
    let mut out = String::from(
        "# Toolbox buttons with no icon\n\nGenerated by `toolbar_mode_tests::icons_needed` from the shipped toolbox forms. \
         Each is drawn as initials in the Compact tool bar until it has a rendered icon. \
         Stacked buttons list every member, since any of them can become the face.\n",
    );
    let mut total = 0;
    let mut tabs: Vec<Category> = Vec::new();
    for set in ToolSet::ALL {
        for tab in set.tabs() {
            if !tabs.contains(&tab) {
                tabs.push(tab);
            }
        }
    }
    for tab in tabs {
        let form = crate::toolbox::form_for(tab);
        let items = cf::plan(&a.forms, form, a.form_level(), &|_| true);
        let mut controls: Vec<(Control, &str)> = Vec::new();
        for item in items {
            match item {
                Item::Button(c, _) => controls.push((*c, "button")),
                Item::Row(cs, _, _) => controls.extend(cs.into_iter().map(|c| (c, "button"))),
                Item::Flyout { controls: cs, .. } => {
                    controls.extend(cs.into_iter().map(|c| (c, "stack")))
                }
                Item::Hold { controls: cs, .. } => {
                    controls.extend(cs.into_iter().map(|c| (c, "stack")))
                }
                Item::Menu {
                    controls: cs,
                    icon,
                    compact_icon,
                    ..
                } if icon.is_none() && compact_icon.is_none() => {
                    controls.extend(cs.into_iter().map(|c| (c, "menu")))
                }
                _ => {}
            }
        }
        let mut rows = Vec::new();
        for (control, kind) in controls {
            let Some(line) = control.command.as_deref() else {
                continue;
            };
            if control.widget.is_some()
                || crate::toolbox_form::control_icon(&control, line).is_some()
                || control.compact_icon.is_some()
            {
                continue;
            }
            if !seen.insert(line.to_owned()) {
                continue;
            }
            let label = if control.label.is_empty() {
                crate::ui_text::command_title(line)
            } else {
                control.label.clone()
            };
            rows.push(format!("| {label} | `{line}` | {kind} |"));
        }
        if rows.is_empty() {
            continue;
        }
        total += rows.len();
        out.push_str(&format!(
            "\n## {} ({})\n\n| Button | Command | Kind |\n| --- | --- | --- |\n{}\n",
            tab.label(),
            rows.len(),
            rows.join("\n")
        ));
    }
    out.push_str(&format!(
        "\nTotal: {total} buttons (each command counted once, in the first tab that has it).\n"
    ));
    if let Ok(path) = std::env::var("OPERANDI_ICONS_NEEDED") {
        std::fs::write(path, &out).unwrap();
    }
    // Every shipped toolbox button has an icon in Compact (2026-11-30).
    assert_eq!(total, 0, "{out}");
}
