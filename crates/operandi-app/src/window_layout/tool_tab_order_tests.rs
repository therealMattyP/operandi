//! Dragging the tool tabs along the strip reorders them (TMB-41, #208).
use crate::tests::{draw, pointer};
use crate::toolbox::Category;
use crate::*;

const SIZE: Vec2 = vec2(1440., 900.);

fn model() -> (Operandi, Context) {
    let root = crate::layouts_tests::data_root();
    let ctx = Context::default();
    let mut a = crate::layouts_tests::launch(&root, &ctx);
    idle(&mut a, &ctx);
    (a, ctx)
}

fn idle(a: &mut Operandi, ctx: &Context) {
    for _ in 0..3 {
        draw(a, ctx, SIZE, vec![]);
    }
}

fn tab(a: &Operandi, label: &str) -> Rect {
    a.toolbox_rects[&format!("Category {label}")]
}

fn drag(a: &mut Operandi, ctx: &Context, from: Pos2, to: Pos2) {
    draw(a, ctx, SIZE, vec![Event::PointerMoved(from)]);
    draw(a, ctx, SIZE, vec![pointer(from, true, Modifiers::NONE)]);
    for step in 1..=8 {
        let at = from.lerp(to, step as f32 / 8.);
        draw(a, ctx, SIZE, vec![Event::PointerMoved(at)]);
    }
    draw(a, ctx, SIZE, vec![pointer(to, false, Modifiers::NONE)]);
    idle(a, ctx);
}

#[test]
fn dragging_a_tab_moves_it_and_the_order_is_kept() {
    let (mut a, ctx) = model();
    assert_eq!(a.ordered_tabs()[0], Category::Create);
    let shown = a.category;
    // Curve, the last tab, dropped above Create.
    let from = tab(&a, "Curve").center();
    let to = pos2(from.x, tab(&a, "Main").top() + 2.);
    drag(&mut a, &ctx, from, to);
    let order = a.ordered_tabs();
    assert_eq!(order[0], Category::Curve, "{order:?}");
    assert_eq!(order[1], Category::Create);
    assert!(
        tab(&a, "Curve").top() < tab(&a, "Main").top(),
        "drawn first"
    );
    assert_eq!(a.category, shown, "a drag doesn't open the tab");
    // Kept, app-wide, by set.
    assert_eq!(a.layouts.tab_order["Model"][0], "Curve");
    // Ctrl+Tab follows the strip's order: Curve is now before Create.
    a.category = Category::Curve;
    assert!(a.step_tool_tab(None, 1));
    assert_eq!(a.category, Category::Create);
    // Reset Tab Order: built-in again, nothing kept.
    a.reset_tool_tab_order();
    idle(&mut a, &ctx);
    assert_eq!(a.ordered_tabs()[0], Category::Create);
    assert!(!a.layouts.tab_order.contains_key("Model"));
}

/// Sylvain, 2026-12-03: only upward moves worked; the tabs below the
/// dragged one weren't drawn yet when the drop was worked out.
#[test]
fn a_tab_dragged_down_moves_down() {
    let (mut a, ctx) = model();
    let from = tab(&a, "Main").center();
    let to = pos2(from.x, tab(&a, "Edit").bottom() - 2.);
    drag(&mut a, &ctx, from, to);
    let order = a.ordered_tabs();
    let at = |c| order.iter().position(|&t| t == c).unwrap();
    assert!(at(Category::Create) > at(Category::Duplicate), "{order:?}");
    assert_eq!(order[0], Category::Select);
}

#[test]
fn a_click_still_opens_a_tab() {
    let (mut a, ctx) = model();
    let at = tab(&a, "Edge").center();
    drag(&mut a, &ctx, at, at + vec2(0., 2.));
    assert_eq!(a.category, Category::Edge);
    let at = tab(&a, "Select").center();
    drag(&mut a, &ctx, at, at + vec2(0., 5.));
    assert_eq!(a.category, Category::Select);
    assert_eq!(a.ordered_tabs()[0], Category::Create, "no reorder");
    assert!(a.layouts.tab_order.is_empty());
}

#[test]
fn saved_tab_aliases_do_not_repeat_in_the_strip_or_keyboard_cycle() {
    let (mut a, ctx) = model();
    a.layouts.tab_order.insert(
        "Model".into(),
        ["Edge", "Curve", " edge "].map(String::from).into(),
    );
    idle(&mut a, &ctx);
    assert_eq!(a.ordered_tabs().len(), a.layouts.tool_set.tabs().len());
    a.category = Category::Curve;
    assert!(a.step_tool_tab(None, 1));
    assert_eq!(a.category, Category::Create);
}

#[test]
fn moving_visible_tabs_preserves_a_hidden_tab_across_restart() {
    let (mut a, _) = model();
    let root = a.environment.paths().data_root().to_path_buf();
    a.move_tool_tab(Category::Curve, 0);
    a.execute("operandi.toolbox.set Game");
    a.move_tool_tab(Category::Rig, 1);
    crate::anim_switch::set_for_test(false);
    a.move_tool_tab(Category::Baking, 0);
    crate::anim_switch::set_for_test(true);

    let mut reopened = crate::layouts_tests::launch(&root, &Context::default());
    reopened.execute("operandi.toolbox.set Game");
    assert_eq!(
        reopened.ordered_tabs(),
        [Category::Baking, Category::Rig, Category::GameVertexMap]
    );
    reopened.reset_tool_tab_order();
    let mut reset = crate::layouts_tests::launch(&root, &Context::default());
    reset.execute("operandi.toolbox.set Game");
    assert_eq!(reset.ordered_tabs(), reset.layouts.tool_set.tabs());
    reset.execute("operandi.toolbox.set Model");
    assert_eq!(reset.ordered_tabs()[0], Category::Curve);
}

#[test]
fn releasing_outside_the_visible_strip_cancels_the_move() {
    let (mut a, ctx) = model();
    let from = tab(&a, "Main").center();
    let target = tab(&a, "Edit").center() + vec2(120., 0.);
    drag(&mut a, &ctx, from, target);
    assert_eq!(a.ordered_tabs(), a.layouts.tool_set.tabs());
    assert!(a.layouts.tab_order.is_empty());
}

#[test]
fn secondary_drag_leaves_tab_order_alone() {
    let (mut a, ctx) = model();
    let from = tab(&a, "Main").center();
    let to = tab(&a, "Edit").center();
    draw(&mut a, &ctx, SIZE, vec![Event::PointerMoved(from)]);
    let secondary = |pos, pressed| Event::PointerButton {
        pos,
        pressed,
        button: PointerButton::Secondary,
        modifiers: Modifiers::NONE,
    };
    draw(&mut a, &ctx, SIZE, vec![secondary(from, true)]);
    draw(&mut a, &ctx, SIZE, vec![Event::PointerMoved(to)]);
    draw(&mut a, &ctx, SIZE, vec![secondary(to, false)]);
    assert!(a.layouts.tab_order.is_empty());
}

#[test]
fn escape_cancels_a_tab_drag_in_compact_mode() {
    let (mut a, ctx) = model();
    a.execute("operandi.toolbox.mode compact");
    idle(&mut a, &ctx);
    let from = tab(&a, "Edit").center();
    let to = tab(&a, "Main").center();
    draw(&mut a, &ctx, SIZE, vec![Event::PointerMoved(from)]);
    draw(
        &mut a,
        &ctx,
        SIZE,
        vec![pointer(from, true, Modifiers::NONE)],
    );
    draw(&mut a, &ctx, SIZE, vec![Event::PointerMoved(to)]);
    draw(&mut a, &ctx, SIZE, vec![crate::tests::key(Key::Escape)]);
    draw(
        &mut a,
        &ctx,
        SIZE,
        vec![pointer(to, false, Modifiers::NONE)],
    );
    assert!(a.layouts.tab_order.is_empty());
    drag(&mut a, &ctx, from, to);
    assert_eq!(a.ordered_tabs()[0], Category::Edit);
}

#[test]
fn collapsed_tab_drag_keeps_the_source_flyout_while_crossing_tabs() {
    let (mut a, ctx) = model();
    a.execute("operandi.toolbox.mode collapsed");
    idle(&mut a, &ctx);
    let from = tab(&a, "Main").center();
    let to = tab(&a, "Edit").center();
    draw(&mut a, &ctx, SIZE, vec![Event::PointerMoved(from)]);
    draw(
        &mut a,
        &ctx,
        SIZE,
        vec![pointer(from, true, Modifiers::NONE)],
    );
    draw(&mut a, &ctx, SIZE, vec![Event::PointerMoved(to)]);
    assert_eq!(a.toolbar.flyout, Some(Category::Create));
    assert_eq!(a.category, Category::Create);
    draw(
        &mut a,
        &ctx,
        SIZE,
        vec![pointer(to, false, Modifiers::NONE)],
    );
    assert_eq!(a.ordered_tabs()[0], Category::Select);
    assert_eq!(a.category, Category::Create);
}

#[test]
fn reorder_and_reset_record_replayable_ui_commands_for_the_named_set() {
    use operandi_core::{CommandClass, Source};
    let (mut a, ctx) = model();
    a.execute("operandi.toolbox.set Setup");
    idle(&mut a, &ctx);
    let undo = a.editor.history.undo.len();
    let from = tab(&a, "Inverse Kinematics").center();
    let to = tab(&a, "Setup").top() + 2.;
    drag(&mut a, &ctx, from, pos2(from.x, to));
    let moved = a.history.log.records.back().unwrap().clone();
    assert_eq!(
        (moved.source, moved.class),
        (Source::Button, CommandClass::Ui)
    );
    assert_eq!(a.ordered_tabs()[0], Category::InverseKinematics);
    let tab_at = tab(&a, "Setup").center();
    let right_click = |pressed| Event::PointerButton {
        pos: tab_at,
        button: PointerButton::Secondary,
        pressed,
        modifiers: Modifiers::NONE,
    };
    draw(&mut a, &ctx, SIZE, vec![Event::PointerMoved(tab_at)]);
    draw(
        &mut a,
        &ctx,
        SIZE,
        vec![right_click(true), right_click(false)],
    );
    let menu = draw(&mut a, &ctx, SIZE, vec![]);
    let reset_at = menu
        .shapes
        .iter()
        .find_map(|shape| match &shape.shape {
            egui::Shape::Text(text) if text.galley.text() == "Reset Tab Order" => {
                Some(text.pos + text.galley.size() * 0.5)
            }
            _ => None,
        })
        .expect("Reset Tab Order in the tab's menu");
    drag(&mut a, &ctx, reset_at, reset_at);
    let reset = a.history.log.records.back().unwrap().clone();
    assert_eq!(
        (reset.source, reset.class),
        (Source::Menu, CommandClass::Ui)
    );

    a.execute("operandi.toolbox.set UV");
    a.execute_reporting(Source::Script, &moved.line).unwrap();
    let query = "operandi.toolbox.tabOrder set:Setup order:?";
    let answer = a.app_query(query).unwrap();
    assert_eq!(answer.split(',').next(), Some("Inverse Kinematics"));
    assert_eq!(
        operandi_core::command_record::class_of_line(query),
        CommandClass::Quiet
    );
    for value in ["Typo", "Setup,Setup", "Weighting"] {
        let line = format!("operandi.toolbox.tabOrder Setup {value}");
        assert!(a.execute_reporting(Source::Script, &line).is_err());
        assert_eq!(a.app_query(query).unwrap(), answer);
    }
    a.execute_reporting(Source::Script, &reset.line).unwrap();
    assert!(!a.layouts.tab_order.contains_key("Setup"));
    assert_eq!(a.category, Category::Uv);
    assert_eq!(a.editor.history.undo.len(), undo);
}
