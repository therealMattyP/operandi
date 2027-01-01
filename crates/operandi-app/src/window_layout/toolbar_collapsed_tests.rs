//! The Collapsed tool bar (TMB-09, TMB-10, TMB-11, TMB-30).
use crate::tests::draw;
use crate::toolbar_mode::{ToolbarMode, collapsed_width};
use crate::toolbox::Category;
use crate::*;
use operandi_layout::Pane;

const SIZE: Vec2 = vec2(1440., 900.);

fn collapsed() -> (Operandi, Context) {
    let root = crate::layouts_tests::data_root();
    let ctx = Context::default();
    let mut a = crate::layouts_tests::launch(&root, &ctx);
    with_box(&mut a);
    a.execute("operandi.toolbox.mode collapsed");
    idle(&mut a, &ctx);
    (a, ctx)
}

/// A box to work on (as tests::box_app makes).
fn with_box(a: &mut Operandi) {
    a.activate(Tool::Box);
    a.run(Command::Preview(Parameters {
        size: DVec3::splat(2.),
        ..Default::default()
    }));
    a.run(Command::Apply);
    a.run(Command::Drop);
}

fn idle(a: &mut Operandi, ctx: &Context) {
    for _ in 0..3 {
        draw(a, ctx, SIZE, vec![]);
    }
}

fn leaf(a: &Operandi, pane: Pane) -> Rect {
    let tiles = &a.views.main.tiles;
    let id = tiles.find_pane(&pane).unwrap();
    tiles.rect(id).unwrap()
}

fn hover(a: &mut Operandi, ctx: &Context, at: Pos2) {
    draw(a, ctx, SIZE, vec![Event::PointerMoved(at)]);
}

fn click(a: &mut Operandi, ctx: &Context, at: Pos2) {
    hover(a, ctx, at);
    for pressed in [true, false] {
        draw(
            a,
            ctx,
            SIZE,
            vec![crate::tests::pointer(at, pressed, Modifiers::NONE)],
        );
    }
}

#[test]
fn collapsed_is_only_the_strip_and_the_view_starts_after_it() {
    let (a, _ctx) = collapsed();
    assert_eq!(a.toolbar_mode(), ToolbarMode::Collapsed);
    let tools = leaf(&a, Pane::Toolbox);
    assert!((tools.width() - collapsed_width()).abs() < 1.5, "{tools:?}");
    let view = leaf(&a, Pane::Viewport(a.active_view));
    // Sylvain, 2026-12-02: the strip has its own column and the view
    // starts after it, so nothing of the view (its header, the axes, the
    // info text) sits under the tabs.
    assert!(view.left() >= tools.right() - 0.5, "{view:?} vs {tools:?}");
    // The strip shows without hovering (TMB-09).
    let create = a.toolbox_rects["Category Main"];
    assert!(tools.contains_rect(create), "{create:?} in {tools:?}");
    assert!(!view.intersects(create), "off the view");
    // Below the views' header row, an inset lower (TMB-08; the
    // maintainer, 2026-12-09).
    let header = view.top() + crate::viewport_buttons::HEADER_CLEARANCE;
    let inset = crate::toolbox::DOCK_PANEL_INSET;
    assert!(
        (create.top() - (header + inset)).abs() < 1.5,
        "{create:?} vs {header}"
    );
    // The grip: a 3 pt bar down the strip's right edge, from the header.
    let grip = a.toolbox_rects["Collapsed strip edge"];
    assert!((grip.width() - crate::toolbar_mode::STRIP_EDGE_GRAB).abs() < 0.5);
    assert!(grip.top() >= header - 0.5, "{grip:?} vs {header}");
    let strip = a.toolbar.collapsed_strip.unwrap();
    assert!((grip.right() - strip.right()).abs() < 0.5);
    assert!(
        a.toolbar.flyout_rect.is_none(),
        "no pop-out until a tab is hovered"
    );
    assert!(!a.toolbox_rects.contains_key("Move"));
}

#[test]
fn hovering_a_tab_opens_its_tools_beside_the_strip_and_leaving_closes_it() {
    // TMB-11.
    let (mut a, ctx) = collapsed();
    let polygon = a.toolbox_rects["Category Polygon"].center();
    hover(&mut a, &ctx, polygon);
    idle(&mut a, &ctx);
    assert_eq!(a.toolbar.flyout, Some(Category::Polygon));
    assert_eq!(a.category, Category::Polygon, "TMB-10: that tab shows");
    let flyout = a.toolbar.flyout_rect.expect("the pop-out");
    let tools = leaf(&a, Pane::Toolbox);
    assert!(flyout.left() >= tools.right() - 1.);
    let list = a.toolbox_rects["Collapsed flyout tools"].expand(1.);
    assert!(a.form_rects.values().any(|r| list.contains_rect(*r)));
    // TMB-11 (the maintainer, 2026-11-30): icons and names, one tool per
    // row, the pop-out as wide as the longest name needs (Sylvain,
    // 2026-12-02).
    let want = a.collapsed_list_width(&ctx);
    assert!((flyout.width() - want).abs() < 1., "{flyout:?} vs {want}");
    assert!(list.width() > 80., "{list:?}");
    assert!(
        a.form_rects
            .values()
            .any(|r| list.contains_rect(*r) && r.width() > 70.)
    );
    // Another tab switches it.
    let edge = a.toolbox_rects["Category Edge"].center();
    hover(&mut a, &ctx, edge);
    assert_eq!(a.toolbar.flyout, Some(Category::Edge));
    // Moving away closes it.
    let far = leaf(&a, Pane::Viewport(a.active_view)).right_center() - vec2(60., 0.);
    for _ in 0..40 {
        hover(&mut a, &ctx, far);
    }
    assert!(a.toolbar.flyout.is_none());
    assert!(a.toolbar.flyout_rect.is_none());
}

#[test]
fn picking_a_tool_closes_the_pop_out_and_opens_the_properties_popover() {
    // Jason, 2026-11-29 (replacing TMB-30's Tool Properties beside the
    // list): Collapsed brings up the same Tool Properties popover as
    // Compact, until the tool is dropped.
    let (mut a, ctx) = collapsed();
    let deform = a.toolbox_rects["Category Deform"].center();
    hover(&mut a, &ctx, deform);
    idle(&mut a, &ctx);
    let list = a.toolbox_rects["Collapsed flyout tools"].expand(1.);
    let (line, button) = a
        .form_rects
        .iter()
        .filter(|(_, r)| list.contains_rect(**r))
        .map(|(k, r)| (k.clone(), *r))
        .min_by(|x, y| x.1.top().total_cmp(&y.1.top()))
        .expect("a tool button");
    let scene = a.editor.scene.clone();
    click(&mut a, &ctx, button.center());
    idle(&mut a, &ctx);
    assert!(a.tool_is_active(), "{line} started a tool: {}", a.status);
    assert_eq!(a.editor.scene, scene, "the click reached no view");
    assert!(a.toolbar.flyout.is_none(), "the pop-out closed");
    let popover = a.toolbar.popout_rect.expect("Tool Properties pops over");
    let far = leaf(&a, Pane::Viewport(a.active_view)).right_center() - vec2(60., 0.);
    for _ in 0..40 {
        hover(&mut a, &ctx, far);
    }
    assert_eq!(a.toolbar.popout_rect, Some(popover), "stays until dropped");
    hover(&mut a, &ctx, far);
    draw(&mut a, &ctx, SIZE, vec![crate::tests::key(Key::Q)]);
    idle(&mut a, &ctx);
    assert!(!a.tool_is_active(), "{line} dropped: {}", a.status);
    assert!(a.toolbar.popout_rect.is_none());
}

#[test]
fn the_mode_steps_and_collapsed_is_saved_with_the_layout() {
    // TMB-13d, TMB-21.
    assert_eq!(ToolbarMode::Open.step(true), ToolbarMode::Compact);
    assert_eq!(ToolbarMode::Compact.step(true), ToolbarMode::Collapsed);
    assert_eq!(ToolbarMode::Collapsed.step(true), ToolbarMode::Collapsed);
    assert_eq!(ToolbarMode::Collapsed.step(false), ToolbarMode::Compact);
    assert_eq!(ToolbarMode::Open.step(false), ToolbarMode::Open);
    let (mut a, ctx) = collapsed();
    let saved = a.capture_layout().unwrap();
    assert_eq!(saved.toolbar_mode.as_deref(), Some("collapsed"));
    a.execute("operandi.toolbox.mode");
    idle(&mut a, &ctx);
    assert_eq!(a.toolbar_mode(), ToolbarMode::Open, "bare wraps to Open");
    a.apply_layout_doc(&saved).unwrap();
    assert_eq!(a.toolbar_mode(), ToolbarMode::Collapsed);
}

#[test]
fn timing_preferences_drive_the_strip_tooltips_and_holds() {
    // TMB-15, TMB-32. The tabs no longer hide (2026-12-02); the old
    // fields still read and validate.
    use crate::ui_preferences::{NEVER, UiPreferences};
    let mut p = UiPreferences::default();
    p.tool_tabs_pinned = false;
    p.tool_tab_hide_ms = 1000;
    p.compact_tooltip_ms = 100;
    p.stack_hold_ms = 600;
    p.apply();
    assert_eq!(crate::toolbar_mode::tooltip_delay(), 0.1);
    assert_eq!(crate::toolbar_mode::hold_seconds(), 0.6);
    // A Never saved by an earlier test build reads as auto-hide off.
    let mut never = p;
    never.tool_tab_hide_ms = NEVER;
    assert!(crate::prefs_file::PrefsFile::valid(&never));
    assert!(
        !crate::ui_preferences::TAB_HIDE_CHOICES.contains(&NEVER),
        "not offered"
    );
    // Shipped defaults (outside tests the tabs start unpinned).
    let d = UiPreferences::default();
    assert_eq!(
        (d.tool_tab_hide_ms, d.compact_tooltip_ms, d.stack_hold_ms),
        (350, 250, 350)
    );
    let mut odd = d;
    odd.tool_tab_hide_ms = 300;
    assert!(!crate::prefs_file::PrefsFile::valid(&odd));
    // Older files without the fields read the defaults.
    let old: UiPreferences = serde_json::from_str(r#"{"version":1}"#).unwrap();
    assert_eq!(old.tool_tab_hide_ms, 350);
}

#[test]
fn the_popover_comes_back_where_it_was_after_a_restart() {
    let root = crate::layouts_tests::data_root();
    let ctx = Context::default();
    let mut a = crate::layouts_tests::launch(&root, &ctx);
    with_box(&mut a);
    a.execute("operandi.toolbox.mode compact");
    a.activate(Tool::Move);
    idle(&mut a, &ctx);
    let first = a.toolbar.popout_rect.expect("shown");
    a.toolbar.popout_at = Some(first.min + vec2(200., 50.));
    a.toolbar.popout_size = Some(first.size() + vec2(40., 0.));
    idle(&mut a, &ctx);
    let left = a.toolbar.popout_rect.unwrap();
    let saved = a.ui_preferences.tool_properties_popover.expect("saved");
    assert_eq!(saved[0], left.min.x.round() as i32);
    let ctx2 = Context::default();
    let mut b = crate::layouts_tests::launch(&root, &ctx2);
    b.ui_preferences = a.ui_preferences;
    with_box(&mut b);
    b.execute("operandi.toolbox.mode compact");
    b.activate(Tool::Move);
    idle(&mut b, &ctx2);
    let back = b.toolbar.popout_rect.expect("shown");
    assert!((back.min - left.min).length() < 1.5, "{back:?} vs {left:?}");
    assert!((back.size() - left.size()).length() < 1.5);
}

/// The tool bar's handle: the tab strip's right edge, or in Collapsed the
/// floating strip's outer edge.
fn edge(a: &Operandi) -> Pos2 {
    if let Some(edge) = a.toolbox_rects.get("Collapsed strip edge")
        && a.toolbar_mode() == ToolbarMode::Collapsed
    {
        return pos2(edge.center().x, edge.top() + 60.);
    }
    // Jason, 2026-11-29: the strip's right edge is the only handle.
    a.toolbox_rects["Tool tab strip edge"].center()
}

fn drag_edge(a: &mut Operandi, ctx: &Context, to_x: f32) {
    let from = edge(a);
    let to = pos2(to_x, from.y);
    hover(a, ctx, from);
    draw(
        a,
        ctx,
        SIZE,
        vec![crate::tests::pointer(from, true, Modifiers::NONE)],
    );
    for step in 1..=10 {
        hover(a, ctx, from.lerp(to, step as f32 / 10.));
    }
    draw(
        a,
        ctx,
        SIZE,
        vec![crate::tests::pointer(to, false, Modifiers::NONE)],
    );
    idle(a, ctx);
}

#[test]
fn dragging_the_edge_inward_snaps_to_compact_then_collapsed_and_back() {
    // TMB-13b.
    let (mut a, ctx) = collapsed();
    a.execute("operandi.toolbox.mode open");
    idle(&mut a, &ctx);
    let left = leaf(&a, Pane::Toolbox).left();
    let open = a.capture_layout().unwrap();
    let items = leaf(&a, Pane::Items).width();
    drag_edge(&mut a, &ctx, left + 50.);
    assert_eq!(a.toolbar_mode(), ToolbarMode::Compact, "{}", a.status);
    assert!(
        (leaf(&a, Pane::Items).width() - items).abs() < 1.5,
        "the right panels stay"
    );
    let bar = leaf(&a, Pane::Toolbox).width();
    assert!(
        (bar - (crate::toolbar_mode::compact_width() + crate::toolbar_mode::INNER_STRIP_WIDTH))
            .abs()
            < 1.5,
        "the icon column after the drag: {bar}"
    );
    for _ in 0..30 {
        draw(&mut a, &ctx, SIZE, vec![]);
    }
    let bar = leaf(&a, Pane::Toolbox).width();
    assert!(
        (bar - (crate::toolbar_mode::compact_width() + crate::toolbar_mode::INNER_STRIP_WIDTH))
            .abs()
            < 1.5,
        "and it stays: {bar}"
    );
    let right = leaf(&a, Pane::Items);
    drag_edge(&mut a, &ctx, left + 5.);
    assert_eq!(a.toolbar_mode(), ToolbarMode::Collapsed);
    // Jason's report, 2026-11-29: the right panels kept their size.
    assert!((leaf(&a, Pane::Items).width() - right.width()).abs() < 1.5);
    drag_edge(&mut a, &ctx, left + 90.);
    assert_eq!(a.toolbar_mode(), ToolbarMode::Compact);
    drag_edge(&mut a, &ctx, left + 260.);
    assert_eq!(a.toolbar_mode(), ToolbarMode::Open);
    // Back in Open the drag carries on resizing the bar.
    let _ = open;
    assert!(leaf(&a, Pane::Toolbox).width() >= 199.);
}

#[test]
fn a_tool_properties_panel_elsewhere_is_the_only_one() {
    // TMB-43..45.
    let (mut a, ctx) = collapsed();
    a.execute("operandi.toolbox.mode open");
    idle(&mut a, &ctx);
    let props = leaf(&a, Pane::ToolProperties);
    a.execute("operandi.panel.show kind:{Tool Properties}");
    idle(&mut a, &ctx);
    assert!(a.tool_properties_elsewhere(), "{}", a.status);
    assert!(
        a.upper_frame
            .tabs
            .contains(&crate::panel_registry::PanelKind::ToolProperties),
        "a tab beside Items"
    );
    // Open: no Tool Properties under the tools; the bar runs down to where
    // they were.
    let tools = leaf(&a, Pane::Toolbox);
    assert!((tools.bottom() - props.bottom()).abs() < 1.5, "{tools:?}");
    // TMB-45: picking a tool doesn't switch tabs to it.
    let front = a.upper_frame.front();
    a.activate(Tool::Move);
    idle(&mut a, &ctx);
    assert_eq!(a.upper_frame.front(), front);
    // Compact: no popover, and the bar narrows to its icons (Jason's
    // report, 2026-11-29: it kept Tool Properties' room).
    a.execute("operandi.toolbox.mode compact");
    idle(&mut a, &ctx);
    assert!(a.toolbar.popout_rect.is_none());
    let narrow = leaf(&a, Pane::Toolbox).width();
    assert!(
        (narrow - (crate::toolbar_mode::compact_width() + crate::toolbar_mode::INNER_STRIP_WIDTH))
            .abs()
            < 1.5,
        "{narrow}"
    );
    let view = leaf(&a, Pane::Viewport(a.active_view)).center();
    hover(&mut a, &ctx, view);
    draw(&mut a, &ctx, SIZE, vec![crate::tests::key(Key::Q)]);
    // Collapsed: the pop-out lists tools only and closes once one is
    // picked.
    a.execute("operandi.toolbox.mode collapsed");
    idle(&mut a, &ctx);
    let strip = leaf(&a, Pane::Toolbox).width();
    assert!((strip - collapsed_width()).abs() < 1.5, "{strip}");
    let deform = a.toolbox_rects["Category Deform"].center();
    hover(&mut a, &ctx, deform);
    idle(&mut a, &ctx);
    let list = a.toolbox_rects["Collapsed flyout tools"].expand(1.);
    let button = a
        .form_rects
        .values()
        .filter(|r| list.contains_rect(**r))
        .min_by(|x, y| x.top().total_cmp(&y.top()))
        .copied()
        .expect("a tool");
    click(&mut a, &ctx, button.center());
    idle(&mut a, &ctx);
    assert!(a.tool_is_active());
    assert!(a.toolbar.flyout.is_none(), "closed once a tool was picked");
    assert!(a.toolbar.popout_rect.is_none(), "the panel is the only one");
}

#[test]
fn the_pop_out_lists_one_tool_per_row_with_its_name_under_the_headers() {
    // TMB-11 (revised 2026-11-29, kept by the maintainer 2026-11-30): even
    // the Main tab's primitives, which Open puts four to a row, get a
    // row each with icon and name.
    let (mut a, ctx) = collapsed();
    let create = a.toolbox_rects["Category Main"].center();
    hover(&mut a, &ctx, create);
    idle(&mut a, &ctx);
    let list = a.toolbox_rects["Collapsed flyout tools"].expand(1.);
    let rows: Vec<Rect> = a
        .form_rects
        .values()
        .copied()
        .filter(|r| list.contains_rect(*r))
        .collect();
    assert!(
        rows.len() > 5,
        "{} rows; list {list:?}; some {:?}",
        rows.len(),
        a.form_rects.iter().take(4).collect::<Vec<_>>()
    );
    for r in &rows {
        assert!(r.width() > list.width() - 20., "a full-width row: {r:?}");
    }
    let header = a.toolbox_rects["Primitives"];
    assert!(list.contains_rect(header), "the group header shows");
    let cube = a.toolbox_rects["Cube"];
    assert!(cube.top() > header.bottom());
    // Cube and Sphere are on rows of their own.
    let sphere = a.toolbox_rects["Sphere"];
    assert!(sphere.top() >= cube.bottom() - 0.5, "{cube:?} {sphere:?}");
}

#[test]
fn same_as_open_puts_open_s_rows_under_the_headers() {
    // TMB-11 (Jason, 2026-12-31): a choice in the Form Editor. The shapes
    // stay four to a row, named tools keep their names, and Open's words
    // (Cut, Copy, Paste, Measure) are icons.
    let (mut a, ctx) = collapsed();
    a.execute("operandi.toolbox.buttons collapsed rows");
    a.run(Command::Mode(Mode::Edge));
    let create = a.toolbox_rects["Category Main"].center();
    hover(&mut a, &ctx, create);
    idle(&mut a, &ctx);
    let out = draw(&mut a, &ctx, SIZE, vec![]);
    let list = a.toolbox_rects["Collapsed flyout tools"].expand(1.);
    let header = a.toolbox_rects["Primitives"];
    assert!(list.contains_rect(header), "the group header shows");
    let row = |keys: [&str; 4]| keys.map(|k| a.form_rects[k]);
    let shapes = row(["Cube", "Sphere", "Cylinder", "Torus"]);
    assert!(shapes[0].top() > header.bottom());
    for pair in shapes.windows(2) {
        assert_eq!(pair[0].top(), pair[1].top(), "one row: {shapes:?}");
    }
    let cut = a.form_rects["Cut Selection"];
    assert_eq!(cut.height(), crate::toolbox::cell_height(), "an icon cell");
    assert_eq!(cut.top(), a.form_rects["Paste Selection"].top());
    let shown = format!("{:?}", out.shapes);
    let named = |name: &str| shown.contains(&format!("\"{name}\""));
    assert!(!named("Cut") && !named("Measure"), "icons, not words");
    assert!(named("DForm") && named("Commands"), "names stay");
}

#[test]
fn the_pop_out_fits_the_longest_name() {
    // Sylvain, 2026-12-02: wide enough for every tool's full name, as
    // Compact's column with names; still narrower than the bar in Open.
    let (mut a, ctx) = collapsed();
    let open = a
        .toolbar
        .popout_width
        .expect("the bar's width in Open is remembered");
    let create = a.toolbox_rects["Category Main"].center();
    hover(&mut a, &ctx, create);
    idle(&mut a, &ctx);
    let flyout = a.toolbar.flyout_rect.expect("the pop-out");
    // "Snaps and Precision" is the Main tab's longest name.
    let font = FontId::proportional(crate::typography::STANDARD_SIZE);
    let name = ctx
        .fonts_mut(|f| f.layout_no_wrap("Snaps and Precision".into(), font, Color32::WHITE))
        .size()
        .x;
    assert!(flyout.width() > name + 8., "{flyout:?} vs {name}");
    assert!(flyout.width() < open, "{flyout:?} vs Open's {open}");
}

#[test]
fn same_as_open_is_as_wide_as_open_s_tools() {
    let (mut a, ctx) = collapsed();
    a.execute("operandi.toolbox.buttons collapsed rows");
    let open = a
        .toolbar
        .popout_width
        .expect("the bar's width in Open is remembered");
    let create = a.toolbox_rects["Category Main"].center();
    hover(&mut a, &ctx, create);
    idle(&mut a, &ctx);
    let flyout = a.toolbar.flyout_rect.expect("the pop-out");
    let least = crate::toolbar_mode::OPEN_DEFAULT;
    let tools = open.max(least) - crate::toolbar_mode::INNER_STRIP_WIDTH;
    assert!((flyout.width() - tools).abs() < 1., "{flyout:?} vs {tools}");
    // A bar dragged narrow in Open doesn't squeeze it.
    a.toolbar.popout_width = Some(80.);
    let least = least - crate::toolbar_mode::INNER_STRIP_WIDTH;
    assert!((a.collapsed_list_width(&ctx) - least).abs() < 0.01);
}

#[test]
fn the_pop_out_sits_in_front_of_its_tab_inside_the_view() {
    // Sylvain, 2026-11-30: next to the hovered tab, centred on it, but
    // never over the view's header row nor past its bottom.
    let (mut a, ctx) = collapsed();
    let view = leaf(&a, Pane::Viewport(a.active_view));
    let header = view.top() + crate::viewport_buttons::HEADER_CLEARANCE;
    let inset = crate::toolbox::DOCK_PANEL_INSET;
    for tab in ["Main", "Edge", "Curve"] {
        let at = a.toolbox_rects[&format!("Category {tab}")];
        hover(&mut a, &ctx, at.center());
        idle(&mut a, &ctx);
        let flyout = a.toolbar.flyout_rect.expect("the pop-out");
        assert!(flyout.top() >= header - 0.5, "{tab}: under the header");
        assert!(
            flyout.bottom() <= view.bottom() + 1.,
            "{tab}: inside the view"
        );
        assert!(flyout.left() < at.right() + 20., "{tab}: beside its tab");
        // Centred on the tab, unless that would leave the view.
        let centred = at.center().y - flyout.height() / 2.;
        if centred >= header - 0.5 && centred + flyout.height() <= view.bottom() + 0.5 {
            assert!(
                (flyout.center().y - at.center().y).abs() < 1.5,
                "{tab}: {flyout:?} {at:?}"
            );
        } else {
            assert!(
                (flyout.bottom() - view.bottom()).abs() < 1.5
                    || (flyout.top() - header).abs() < 1.5,
                "{tab}: moved into the view"
            );
        }
        // Only as tall as its tools, when they fit (one tool per row,
        // Main's are taller than the view and scroll).
        let content = a
            .toolbar
            .flyout_content
            .iter()
            .find(|(t, _)| {
                format!("Category {}", a.category_tab_label(*t)) == format!("Category {tab}")
            })
            .map_or(0., |(_, h)| *h);
        if content + 2. * inset > flyout.height() + 0.5 {
            continue;
        }
        let list = a.toolbox_rects["Collapsed flyout tools"].expand(1.);
        let bottom = a
            .form_rects
            .values()
            .filter(|r| list.contains_rect(**r))
            .map(|r| r.bottom())
            .fold(0., f32::max);
        assert!(
            flyout.bottom() - bottom < 3. * inset + 2.,
            "{tab}: no empty tail"
        );
    }
}

#[test]
fn the_right_panels_resize_in_every_mode() {
    // Jason's report, 2026-11-29: in Compact the right column's edge
    // didn't move.
    for mode in ["open", "compact", "collapsed"] {
        let (mut a, ctx) = collapsed();
        a.execute(&format!("operandi.toolbox.mode {mode}"));
        idle(&mut a, &ctx);
        let items = leaf(&a, Pane::Items);
        let view = leaf(&a, Pane::Viewport(a.active_view));
        let edge = pos2((view.right() + items.left()) / 2., items.center().y + 100.);
        let to = edge - vec2(120., 0.);
        hover(&mut a, &ctx, edge);
        draw(
            &mut a,
            &ctx,
            SIZE,
            vec![crate::tests::pointer(edge, true, Modifiers::NONE)],
        );
        for step in 1..=6 {
            hover(&mut a, &ctx, edge.lerp(to, step as f32 / 6.));
        }
        draw(
            &mut a,
            &ctx,
            SIZE,
            vec![crate::tests::pointer(to, false, Modifiers::NONE)],
        );
        idle(&mut a, &ctx);
        let wider = leaf(&a, Pane::Items).width();
        assert!(
            wider > items.width() + 60.,
            "{mode}: {} -> {wider}",
            items.width()
        );
    }
}

#[test]
fn only_an_open_tool_properties_tab_counts_as_elsewhere() {
    // TMB-44: the tool bar's own Tool Properties isn't a panel elsewhere,
    // and neither is a tab that was opened and closed again.
    let (mut a, ctx) = collapsed();
    a.execute("operandi.toolbox.mode open");
    idle(&mut a, &ctx);
    assert!(a.views.panes().contains(&Pane::ToolProperties));
    assert!(!a.tool_properties_elsewhere(), "the built-in one");
    a.execute("operandi.panel.show kind:{Tool Properties}");
    idle(&mut a, &ctx);
    assert!(a.tool_properties_elsewhere());
    a.upper_frame
        .remove(crate::panel_registry::PanelKind::ToolProperties);
    idle(&mut a, &ctx);
    assert!(!a.tool_properties_elsewhere(), "closed again");
    // And a saved layout reopened without it.
    let saved = a.capture_layout().unwrap();
    a.apply_layout_doc(&saved).unwrap();
    idle(&mut a, &ctx);
    assert!(!a.tool_properties_elsewhere());
}

#[test]
fn the_panels_hold_still_frame_after_frame_in_every_mode() {
    // Jason's report, 2026-11-29: the sizes drifted while the bar was
    // narrow; and Open comes back exactly as it was.
    let (mut a, ctx) = collapsed();
    a.execute("operandi.toolbox.mode open");
    idle(&mut a, &ctx);
    let tools = leaf(&a, Pane::Toolbox);
    let items = leaf(&a, Pane::Items);
    for mode in ["compact", "collapsed"] {
        a.execute(&format!("operandi.toolbox.mode {mode}"));
        idle(&mut a, &ctx);
        let view = leaf(&a, Pane::Viewport(a.active_view));
        for _ in 0..60 {
            draw(&mut a, &ctx, SIZE, vec![]);
        }
        let now = leaf(&a, Pane::Items);
        assert!(
            (now.width() - items.width()).abs() < 1.,
            "{mode}: {items:?} -> {now:?}"
        );
        let later = leaf(&a, Pane::Viewport(a.active_view));
        assert!(
            (later.right() - view.right()).abs() < 1.,
            "{mode}: {view:?} -> {later:?}"
        );
    }
    a.execute("operandi.toolbox.mode open");
    idle(&mut a, &ctx);
    assert!((leaf(&a, Pane::Toolbox).width() - tools.width()).abs() < 1.);
    assert!((leaf(&a, Pane::Items).width() - items.width()).abs() < 1.);
}

#[test]
fn compact_is_the_icon_column_wide_however_it_is_reached() {
    // Jason's report, 2026-11-29: the icon column squeezed thin.
    let want = crate::toolbar_mode::compact_width() + crate::toolbar_mode::INNER_STRIP_WIDTH;
    let check = |a: &Operandi, how: &str| {
        let bar = leaf(a, Pane::Toolbox).width();
        assert!((bar - want).abs() < 1.5, "{how}: {bar}");
    };
    let (mut a, ctx) = collapsed();
    // From Collapsed by dragging the strip's edge outward.
    a.execute("operandi.toolbox.mode collapsed");
    idle(&mut a, &ctx);
    let x = edge(&a).x;
    drag_edge(&mut a, &ctx, x + 60.);
    assert_eq!(a.toolbar_mode(), ToolbarMode::Compact, "{}", a.status);
    check(&a, "edge drag out");
    // With Tool Properties as a panel elsewhere.
    a.execute("operandi.panel.show kind:{Tool Properties}");
    idle(&mut a, &ctx);
    check(&a, "panel elsewhere");
    // After a few round trips.
    for mode in ["open", "collapsed", "compact", "open", "compact"] {
        a.execute(&format!("operandi.toolbox.mode {mode}"));
        idle(&mut a, &ctx);
    }
    for _ in 0..30 {
        draw(&mut a, &ctx, SIZE, vec![]);
    }
    check(&a, "round trips");
}

#[test]
fn the_bar_opens_and_closes_cleanly_again_and_again() {
    // Jason's report, 2026-11-29: the bar stopped collapsing and opening
    // properly. Ten rounds through every mode, by command and by the
    // side tab: each mode has its width and the others hold theirs.
    let (mut a, ctx) = collapsed();
    a.execute("operandi.toolbox.mode open");
    idle(&mut a, &ctx);
    let open = leaf(&a, Pane::Toolbox).width();
    let items = leaf(&a, Pane::Items).width();
    let check = |a: &Operandi, round: usize| {
        let bar = leaf(a, Pane::Toolbox).width();
        let want = match a.toolbar_mode() {
            ToolbarMode::Open => open,
            ToolbarMode::Compact => {
                crate::toolbar_mode::compact_width() + crate::toolbar_mode::INNER_STRIP_WIDTH
            }
            ToolbarMode::Collapsed => collapsed_width(),
        };
        assert!(
            (bar - want).abs() < 1.5,
            "round {round} {:?}: {bar} not {want}",
            a.toolbar_mode()
        );
        let right = leaf(a, Pane::Items).width();
        assert!(
            (right - items).abs() < 1.,
            "round {round}: right panels {right} not {items}"
        );
    };
    for round in 0..10 {
        for mode in [
            "compact",
            "collapsed",
            "open",
            "collapsed",
            "compact",
            "open",
        ] {
            a.execute(&format!("operandi.toolbox.mode {mode}"));
            idle(&mut a, &ctx);
            check(&a, round);
        }
        // And by dragging the edge: in to Compact, in to Collapsed, out
        // to Compact, out to Open.
        let left = leaf(&a, Pane::Viewport(a.active_view))
            .left()
            .min(leaf(&a, Pane::Toolbox).left());
        for (x, want) in [
            (50., ToolbarMode::Compact),
            (5., ToolbarMode::Collapsed),
            (90., ToolbarMode::Compact),
            // Out to Open's width: Open follows the pointer (Sylvain,
            // 2026-12-02), so this is where it comes back.
            (open, ToolbarMode::Open),
        ] {
            drag_edge(&mut a, &ctx, left + x);
            assert_eq!(a.toolbar_mode(), want, "round {round}");
            check(&a, round);
        }
    }
    assert_eq!(a.toolbar_mode(), ToolbarMode::Open);
}

fn drag_from(a: &mut Operandi, ctx: &Context, from: Pos2, to: Pos2) {
    hover(a, ctx, from);
    draw(
        a,
        ctx,
        SIZE,
        vec![crate::tests::pointer(from, true, Modifiers::NONE)],
    );
    for step in 1..=10 {
        hover(a, ctx, from.lerp(to, step as f32 / 10.));
    }
    draw(
        a,
        ctx,
        SIZE,
        vec![crate::tests::pointer(to, false, Modifiers::NONE)],
    );
    idle(a, ctx);
}

#[test]
fn the_strips_right_edge_is_the_handle_in_every_mode() {
    // Jason, 2026-11-29: grab the tab strip's right edge in every mode.
    let (mut a, ctx) = collapsed();
    a.execute("operandi.toolbox.mode open");
    idle(&mut a, &ctx);
    let tools = leaf(&a, Pane::Toolbox);
    let edge = |a: &Operandi| a.toolbox_rects["Tool tab strip edge"].center();
    // Open: widening resizes the bar.
    let at = edge(&a);
    drag_from(&mut a, &ctx, at, at + vec2(60., 0.));
    assert_eq!(a.toolbar_mode(), ToolbarMode::Open);
    let wider = leaf(&a, Pane::Toolbox).width();
    assert!(
        (wider - (tools.width() + 60.)).abs() < 3.,
        "{} -> {wider}",
        tools.width()
    );
    // Inward: Compact, then Collapsed.
    let at = edge(&a);
    drag_from(&mut a, &ctx, at, pos2(tools.left() + 50., at.y));
    assert_eq!(a.toolbar_mode(), ToolbarMode::Compact, "{}", a.status);
    let at = edge(&a);
    drag_from(&mut a, &ctx, at, pos2(tools.left() + 5., at.y));
    assert_eq!(a.toolbar_mode(), ToolbarMode::Collapsed);
    // Outward from Collapsed's strip edge, then from Compact's strip.
    let at = a.toolbox_rects["Collapsed strip edge"].center();
    drag_from(&mut a, &ctx, at, at + vec2(80., 0.));
    assert_eq!(a.toolbar_mode(), ToolbarMode::Compact);
    let at = edge(&a);
    drag_from(&mut a, &ctx, at, pos2(tools.left() + 320., at.y));
    assert_eq!(a.toolbar_mode(), ToolbarMode::Open);
    // Back in Open, the bar follows the pointer from Compact's width
    // without a jump (Sylvain, 2026-12-02): it ends where the drag did.
    let open = leaf(&a, Pane::Toolbox).width();
    // (Capped where every button shows whole.)
    let want = a.open_full_width(&ctx).min(320.);
    assert!((open - want).abs() < 3., "{open} after {wider}");
}

#[test]
fn one_drag_of_the_strip_edge_goes_through_every_mode() {
    // Jason, 2026-11-29: a drag stopped at the next mode and had to be
    // started again; one drag now passes Open, Compact and Collapsed and
    // comes back out.
    let (mut a, ctx) = collapsed();
    a.execute("operandi.toolbox.mode open");
    idle(&mut a, &ctx);
    let tools = leaf(&a, Pane::Toolbox);
    let from = a.toolbox_rects["Tool tab strip edge"].center();
    hover(&mut a, &ctx, from);
    draw(
        &mut a,
        &ctx,
        SIZE,
        vec![crate::tests::pointer(from, true, Modifiers::NONE)],
    );
    let mut seen = vec![a.toolbar_mode()];
    let mut go = |a: &mut Operandi, to_x: f32| {
        let start = ctx.input(|i| i.pointer.interact_pos()).unwrap_or(from);
        let to = pos2(to_x, from.y);
        for step in 1..=12 {
            hover(a, &ctx, start.lerp(to, step as f32 / 12.));
            if seen.last() != Some(&a.toolbar_mode()) {
                seen.push(a.toolbar_mode());
            }
        }
    };
    go(&mut a, tools.left() + 5.);
    // The brief hold in Compact on the way through.
    for _ in 0..30 {
        hover(&mut a, &ctx, pos2(tools.left() + 5., from.y));
    }
    go(&mut a, tools.left() + 320.);
    let to = pos2(tools.left() + 320., from.y);
    for _ in 0..30 {
        hover(&mut a, &ctx, to);
        if seen.last() != Some(&a.toolbar_mode()) {
            seen.push(a.toolbar_mode());
        }
    }
    draw(
        &mut a,
        &ctx,
        SIZE,
        vec![crate::tests::pointer(to, false, Modifiers::NONE)],
    );
    idle(&mut a, &ctx);
    use ToolbarMode::*;
    assert_eq!(
        seen,
        [Open, Compact, Collapsed, Compact, Open],
        "{}",
        a.status
    );
    assert!(!a.toolbar.strip_drag, "the release ends the drag");
}

#[test]
fn the_divider_beside_the_bar_does_not_drag() {
    // Jason, 2026-11-29: only the tab strip's edge sizes the bar.
    let (mut a, ctx) = collapsed();
    a.execute("operandi.toolbox.mode open");
    idle(&mut a, &ctx);
    let tools = leaf(&a, Pane::Toolbox);
    let view = leaf(&a, Pane::Viewport(a.active_view));
    let at = pos2((tools.right() + view.left()) / 2., view.bottom() - 40.);
    drag_from(&mut a, &ctx, at, at + vec2(-120., 0.));
    assert_eq!(a.toolbar_mode(), ToolbarMode::Open);
    assert!((leaf(&a, Pane::Toolbox).width() - tools.width()).abs() < 1.);
}

#[test]
fn compact_s_tabs_sit_inside_the_bar_beside_the_icons_with_a_grip() {
    // Sylvain, 2026-12-02: the tabs are part of the bar, flush with its
    // right edge, and a visible 3 pt grip runs down that edge.
    let (mut a, ctx) = collapsed();
    a.execute("operandi.toolbox.mode compact");
    idle(&mut a, &ctx);
    let column = leaf(&a, Pane::Toolbox);
    let strip = a.toolbar.strip_rect.expect("the tab strip shows");
    assert!(
        column.expand(0.5).contains_rect(strip) && (strip.right() - column.right()).abs() < 0.5,
        "{strip:?} in {column:?}"
    );
    let grip = a.toolbox_rects["Tool tab strip edge"];
    assert!((grip.width() - crate::toolbar_mode::STRIP_EDGE_GRAB).abs() < 0.5);
    assert!((grip.right() - strip.right()).abs() < 0.5);
}

#[test]
fn the_tab_strip_starts_at_the_right_height_for_each_mode() {
    let (mut a, ctx) = collapsed();
    for mode in ["open", "compact", "collapsed"] {
        a.execute(&format!("operandi.toolbox.mode {mode}"));
        idle(&mut a, &ctx);
        if mode == "collapsed" {
            let view = leaf(&a, Pane::Viewport(a.active_view));
            let strip = a.toolbar.collapsed_strip.expect("the strip");
            assert!(
                (strip.bottom() - view.bottom()).abs() < crate::toolbox::DOCK_PANEL_INSET + 1.,
                "{mode}: {strip:?} vs {view:?}"
            );
        } else {
            let strip = a.toolbar.strip_rect.expect("the strip");
            let drawer = a.toolbox_rects[crate::tool_tab_cycle::DRAWER];
            assert_eq!(strip.bottom(), drawer.bottom(), "{mode}");
            if mode == "compact" {
                let toolbox_top = leaf(&a, Pane::Toolbox).top() + crate::toolbox::DOCK_PANEL_INSET;
                assert_eq!(
                    strip.top(),
                    toolbox_top + crate::viewport_buttons::HEADER_HEIGHT
                );
                assert_eq!(drawer.top(), toolbox_top);
            } else {
                assert_eq!(strip.top(), drawer.top(), "{mode}");
            }
        }
    }
}

#[test]
fn the_grip_sits_beside_the_open_tab_s_blue_edge() {
    // Sylvain, 2026-11-30: the hovered tab in Collapsed shows its blue
    // edge (UIC-100), which the grip must not cover.
    let (mut a, ctx) = collapsed();
    let edge = a.toolbox_rects["Category Edge"].center();
    hover(&mut a, &ctx, edge);
    idle(&mut a, &ctx);
    assert_eq!(
        a.shown_category(),
        Some(Category::Edge),
        "it is the open tab"
    );
    let surface = a.toolbox_rects["Category Edge surface"];
    let grip = a.toolbox_rects["Collapsed strip edge"];
    assert!(surface.right() <= grip.left() + 0.5, "{surface:?} {grip:?}");
}

#[test]
fn the_pop_out_opens_in_place_without_a_jump() {
    // Sylvain, 2026-11-30: a tab's pop-out is measured unseen first, and
    // remembered, so it never shows at one size or place and then moves.
    let (mut a, ctx) = collapsed();
    let curve = a.toolbox_rects["Category Curve"].center();
    let create = a.toolbox_rects["Category Main"].center();
    hover(&mut a, &ctx, curve);
    idle(&mut a, &ctx);
    let settled = a.toolbar.flyout_rect.unwrap();
    hover(&mut a, &ctx, create);
    idle(&mut a, &ctx);
    // Back to Curve: its first frame is already the settled one.
    hover(&mut a, &ctx, curve);
    assert_eq!(a.toolbar.flyout_rect, Some(settled));
    idle(&mut a, &ctx);
    assert_eq!(a.toolbar.flyout_rect, Some(settled));
}

#[test]
fn no_tab_shows_open_while_nothing_pops_out() {
    // Sylvain, 2026-11-30: the blue edge marks the hovered tab's pop-out;
    // with none open, no tab is open.
    let (mut a, ctx) = collapsed();
    let edge = a.toolbox_rects["Category Edge"];
    let hit = |a: &Operandi| a.toolbox_rects["Category Edge surface"];
    let closed_width = hit(&a).width();
    hover(&mut a, &ctx, edge.center());
    idle(&mut a, &ctx);
    // Open, the tab reaches the strip's inner edge (UIC-100).
    assert!(hit(&a).width() > closed_width, "the hovered tab is open");
    // Away, and after the hide delay, nothing is open.
    let view = leaf(&a, Pane::Viewport(a.active_view));
    hover(&mut a, &ctx, view.center());
    for _ in 0..40 {
        draw(&mut a, &ctx, SIZE, vec![]);
        std::thread::sleep(std::time::Duration::from_millis(25));
    }
    assert!(a.toolbar.flyout.is_none());
    assert!((hit(&a).width() - closed_width).abs() < 0.5, "no tab open");
}

#[test]
fn the_pop_out_draws_no_keys_on_its_buttons() {
    // Sylvain, 2026-11-30: keys overlapped the icons ("Shift+X") and the
    // long names ("Collapse Ctrl+Backspace"); they stay in the tooltips.
    let (mut a, ctx) = collapsed();
    let edge = a.toolbox_rects["Category Edge"].center();
    hover(&mut a, &ctx, edge);
    for _ in 0..3 {
        draw(&mut a, &ctx, SIZE, vec![]);
    }
    let shapes = format!("{:?}", draw(&mut a, &ctx, SIZE, vec![]).shapes);
    assert!(
        shapes.contains("Collapse"),
        "the Edge tab's tools are drawn"
    );
    for key in ["Shift+X", "Ctrl+Backspace", "Shift+Backspace"] {
        assert!(!shapes.contains(key), "{key} drawn on a button");
    }
}

#[test]
fn a_cut_off_button_name_shows_in_full_in_its_tooltip() {
    // UIC-319: a narrow pop-out row cuts "Automatic Retopology..." with
    // "…" (the Collapsed and Compact styles draw their rows through these
    // two buttons); its tooltip gets the whole name before its own text.
    let (mut a, ctx) = collapsed();
    let mut checked = 0;
    let _ = ctx.run(Default::default(), |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| {
            let wide = crate::toolbox::CommandButton {
                size: vec2(400., 30.),
                ..crate::toolbox::CommandButton::row(
                    ui,
                    "Automatic Retopology",
                    "Automatic Retopology...",
                    crate::toolbox::ButtonStyle::TextRow,
                )
            };
            let r = a.command_button(ui, wide);
            assert_eq!(crate::ui_text::with_cut_text(&r, "Shift+R"), "Shift+R");
            let narrow = crate::toolbox::CommandButton {
                size: vec2(90., 30.),
                ..crate::toolbox::CommandButton::row(
                    ui,
                    "Automatic Retopology 2",
                    "Automatic Retopology...",
                    crate::toolbox::ButtonStyle::TextRow,
                )
            };
            let r = a.command_button(ui, narrow);
            assert_eq!(
                crate::ui_text::with_cut_text(&r, "Shift+R"),
                "Automatic Retopology...\nShift+R"
            );
            // A tool's own button (a long tool name in a narrow row).
            let face = crate::toolbox::ToolFace {
                active: false,
                label: "Polygon Bevel With A Long Name",
                tag: None,
                binding: None,
            };
            let r = a.tool_cell(ui, Tool::Box, vec2(90., 30.), false, face);
            assert_eq!(
                crate::ui_text::with_cut_text(&r, "Shortcut: B"),
                "Polygon Bevel With A Long Name\nShortcut: B"
            );
            checked += 1;
        });
    });
    assert_eq!(checked, 1);
}

#[test]
fn cut_text_is_added_to_a_tooltip_that_does_not_name_it() {
    let ctx = Context::default();
    let _ = ctx.run(Default::default(), |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| {
            let r = ui.label("Selection Hit…");
            assert_eq!(crate::ui_text::with_cut_text(&r, "Picks"), "Picks");
            crate::ui_text::note_cut(&r, Some("Selection Hit Size"));
            assert_eq!(
                crate::ui_text::with_cut_text(&r, "How far a click picks"),
                "Selection Hit Size\nHow far a click picks"
            );
            assert_eq!(crate::ui_text::with_cut_text(&r, ""), "Selection Hit Size");
            assert_eq!(
                crate::ui_text::with_cut_text(&r, "Selection Hit Size · 8 px"),
                "Selection Hit Size · 8 px"
            );
            crate::ui_text::note_cut(&r, None);
            assert_eq!(crate::ui_text::with_cut_text(&r, "Picks"), "Picks");
        });
    });
}

#[test]
fn the_top_tab_lines_up_with_the_top_of_its_pop_out_s_first_header() {
    // The maintainer, 2026-12-09 (TMB-08): in its own column the strip
    // starts below the views' header row, so the Main tab's top is
    // level with the top of the pop-out's first group header
    // (Primitives), just under the view's Perspective row; the corner
    // beside that row stays empty.
    let (mut a, ctx) = collapsed();
    assert!(a.toolbar.collapsed_column, "the default Collapsed layout");
    let create = a.toolbox_rects["Category Main"];
    hover(&mut a, &ctx, create.center());
    idle(&mut a, &ctx);
    assert_eq!(a.toolbar.flyout, Some(Category::Create));
    let list = a.toolbox_rects["Collapsed flyout tools"];
    let view = leaf(&a, Pane::Viewport(a.active_view));
    assert!(
        (create.top() - list.top()).abs() < 1.,
        "Create {create:?} vs the pop-out's first header {list:?}"
    );
    assert!(
        create.top() >= view.top() + crate::viewport_buttons::HEADER_HEIGHT,
        "below the view's header row: {create:?} vs {view:?}"
    );
}
