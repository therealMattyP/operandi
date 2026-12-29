//! Several Properties tabs on show at once (property_pages.rs, UIC-100).
use crate::tests::{box_app, draw, draw_held, pointer};
use crate::window_layout::property_pages::{PropertyPages, TabClick};
use crate::*;
use operandi_core::shader_tree::{NewLayer, NodeKind};
use std::collections::BTreeSet;

const SIZE: Vec2 = vec2(1400., 900.);
const CTRL: Modifiers = Modifiers::CTRL;

fn app() -> (Operandi, Context) {
    crate::form::rows::set_folds(BTreeSet::new());
    let mut a = box_app();
    let ctx = Context::default();
    for _ in 0..2 {
        draw(&mut a, &ctx, SIZE, vec![]);
    }
    (a, ctx)
}

fn press(a: &mut Operandi, ctx: &Context, at: Pos2, m: Modifiers) {
    draw(a, ctx, SIZE, vec![Event::PointerMoved(at)]);
    draw_held(a, ctx, SIZE, vec![pointer(at, true, m)], m);
    draw_held(a, ctx, SIZE, vec![pointer(at, false, m)], m);
    draw(a, ctx, SIZE, vec![]);
}

/// Clicks the strip's tab named `tab` with `m` held.
fn click_tab(a: &mut Operandi, ctx: &Context, tab: &str, m: Modifiers) {
    let index = a.property_tabs().iter().position(|t| *t == tab).unwrap();
    let at = a.properties_tab_rects[index].center();
    press(a, ctx, at, m);
}

/// The panel's texts with their places, top to bottom.
fn texts(a: &mut Operandi, ctx: &Context) -> Vec<(String, Pos2)> {
    let strip = a.properties_tab_rects[0];
    let out = draw(a, ctx, SIZE, vec![]);
    let mut found: Vec<(String, Pos2)> = out
        .shapes
        .iter()
        .filter_map(|s| match &s.shape {
            egui::Shape::Text(t) => Some((t.galley.job.text.clone(), t.pos)),
            _ => None,
        })
        .filter(|(_, p)| p.x < strip.left() && p.x > strip.left() - 340. && p.y > strip.top())
        .collect();
    found.sort_by(|a, b| a.1.y.total_cmp(&b.1.y));
    found
}

fn count(texts: &[(String, Pos2)], text: &str) -> usize {
    let mut at: Vec<i32> = texts
        .iter()
        .filter(|(t, _)| t == text)
        .map(|(_, p)| p.y.round() as i32)
        .collect();
    // Bold is drawn twice without a bold face.
    at.dedup();
    at.len()
}

/// Each heading's rect, by tab, in the order they are drawn.
fn headings(a: &mut Operandi, ctx: &Context) -> Vec<(String, Rect)> {
    crate::ui_inventory::take_rects();
    draw(a, ctx, SIZE, vec![]);
    let mut found: Vec<(String, Rect)> = crate::ui_inventory::take_rects()
        .into_iter()
        .filter_map(|(k, r)| Some((k.strip_prefix("properties-tab/")?.to_owned(), r)))
        .collect();
    found.sort_by(|a, b| a.1.top().total_cmp(&b.1.top()));
    found
}

fn heading_names(a: &mut Operandi, ctx: &Context) -> Vec<String> {
    headings(a, ctx).into_iter().map(|(name, _)| name).collect()
}

fn click_heading(a: &mut Operandi, ctx: &Context, tab: &str) {
    let all = headings(a, ctx);
    let (_, rect) = all.iter().find(|(name, _)| name == tab).unwrap();
    press(a, ctx, rect.center(), Modifiers::NONE);
}

#[test]
fn ctrl_click_stacks_tabs_in_strip_order_and_the_last_one_stays() {
    let (mut a, ctx) = app();
    assert!(
        heading_names(&mut a, &ctx).is_empty(),
        "one tab: no heading"
    );
    click_tab(&mut a, &ctx, "Display", CTRL);
    click_tab(&mut a, &ctx, "Surface", CTRL);
    assert_eq!(
        heading_names(&mut a, &ctx),
        ["Mesh", "Surface", "Display"],
        "strip order, not click order"
    );
    // PT-02: each comes off again, except the last.
    for tab in ["Mesh", "Surface", "Display"] {
        click_tab(&mut a, &ctx, tab, CTRL);
    }
    assert_eq!(a.property_pages.picked, ["Display"]);
    assert_eq!(a.properties_tab, "Display");
    assert!(heading_names(&mut a, &ctx).is_empty());
}

#[test]
fn a_plain_click_leaves_one_tab_and_shift_or_option_do_nothing() {
    let (mut a, ctx) = app();
    click_tab(&mut a, &ctx, "Surface", CTRL);
    click_tab(&mut a, &ctx, "Display", CTRL);
    let three = a.property_pages.picked.clone();
    for m in [Modifiers::SHIFT, Modifiers::ALT] {
        click_tab(&mut a, &ctx, "Tags", m);
        click_tab(&mut a, &ctx, "Mesh", m);
        assert_eq!(a.property_pages.picked, three);
    }
    click_tab(&mut a, &ctx, "Surface", Modifiers::NONE);
    assert_eq!(a.property_pages.picked, ["Surface"]);
    // PT-04: Cmd on a Mac is a plain click; Ctrl there adds.
    let cmd = Modifiers {
        mac_cmd: true,
        command: true,
        ..Modifiers::NONE
    };
    assert_eq!(TabClick::from_modifiers(cmd), TabClick::Only);
    let mac_ctrl = Modifiers {
        ctrl: true,
        ..Modifiers::NONE
    };
    assert_eq!(TabClick::from_modifiers(mac_ctrl), TabClick::Toggle);
}

#[test]
fn the_name_row_shows_once_and_folds_with_its_tab() {
    let (mut a, ctx) = app();
    click_tab(&mut a, &ctx, "Surface", Modifiers::NONE);
    click_tab(&mut a, &ctx, "Display", CTRL);
    let shown = texts(&mut a, &ctx);
    assert_eq!(count(&shown, "Name"), 1, "{shown:?}");
    let y = |t: &str| shown.iter().find(|(s, _)| s == t).unwrap().1.y;
    assert!(y("Surface") < y("Name") && y("Name") < y("Display"));
    assert_eq!(count(&shown, "Smoothing"), 1);
    // PT-10/11: folding the first hides its Name; no other tab takes it.
    click_heading(&mut a, &ctx, "Surface");
    let shown = texts(&mut a, &ctx);
    assert_eq!(count(&shown, "Surface"), 1, "the heading stays");
    assert_eq!(count(&shown, "Name"), 0);
    assert_eq!(count(&shown, "Smoothing"), 0);
    // PT-13: alone it shows everything, folded or not.
    click_tab(&mut a, &ctx, "Surface", Modifiers::NONE);
    let shown = texts(&mut a, &ctx);
    assert_eq!((count(&shown, "Name"), count(&shown, "Smoothing")), (1, 1));
    // PT-12: picked with another again, it is still folded.
    click_tab(&mut a, &ctx, "Display", CTRL);
    assert_eq!(count(&texts(&mut a, &ctx), "Smoothing"), 0);
    crate::form::rows::set_folds(BTreeSet::new());
}

/// PT-10 on every kind of Properties: with all its tabs picked, a Name row
/// that any tab has alone shows exactly once.
#[test]
fn every_kind_shows_name_once_with_all_tabs_picked() {
    let (mut a, ctx) = app();
    let check = |a: &mut Operandi, what: &str| {
        let tabs: Vec<String> = a.property_tabs().into_iter().map(str::to_owned).collect();
        let mut alone = 0;
        for tab in &tabs {
            a.properties_tab = tab.clone();
            a.property_pages.picked = vec![tab.clone()];
            draw(a, &ctx, SIZE, vec![]);
            alone = alone.max(count(&texts(a, &ctx), "Name"));
        }
        a.property_pages.picked = tabs.clone();
        draw(a, &ctx, SIZE, vec![]);
        assert_eq!(
            count(&texts(a, &ctx), "Name"),
            alone,
            "{what}, tabs {tabs:?}"
        );
    };
    check(&mut a, "mesh");
    a.upper_frame.show_page(1);
    draw(&mut a, &ctx, SIZE, vec![]);
    let material = a
        .editor
        .scene
        .shader_tree
        .nodes
        .iter()
        .find(|n| matches!(n.kind, NodeKind::Material(_)))
        .map(|n| n.id)
        .unwrap();
    a.shading.selected = vec![material];
    draw(&mut a, &ctx, SIZE, vec![]);
    assert!(a.shader_properties_active());
    check(&mut a, "material");
    a.shading_add(NewLayer::ImageMap);
    draw(&mut a, &ctx, SIZE, vec![]);
    check(&mut a, "texture");
    a.select_render_item();
    draw(&mut a, &ctx, SIZE, vec![]);
    check(&mut a, "render");
}

#[test]
fn adding_a_tab_keeps_the_scroll_offset() {
    let (mut a, ctx) = app();
    click_tab(&mut a, &ctx, "Display", CTRL);
    let at = pos2(
        a.properties_tab_rects[0].left() - 100.,
        a.properties_tab_rects[0].top() + 60.,
    );
    let wheel = Event::MouseWheel {
        unit: egui::MouseWheelUnit::Point,
        delta: vec2(0., -80.),
        modifiers: Modifiers::NONE,
    };
    draw(&mut a, &ctx, SIZE, vec![Event::PointerMoved(at), wheel]);
    for _ in 0..30 {
        draw(&mut a, &ctx, SIZE, vec![]);
    }
    let top = |a: &mut Operandi| headings(a, &ctx)[0].1.top();
    let scrolled = top(&mut a);
    click_tab(&mut a, &ctx, "Tags", CTRL);
    assert_eq!(a.property_pages.picked.len(), 3);
    assert!((top(&mut a) - scrolled).abs() < 0.5);
    let strip_top = a.properties_tab_rects[0].top();
    assert!(scrolled < strip_top, "it did scroll: {scrolled}");
}

#[test]
fn a_change_of_item_keeps_the_tabs_both_have() {
    let (mut a, ctx) = app();
    let mesh = a.editor.scene.active().unwrap().id;
    a.run(Command::NewCamera);
    let camera = a
        .editor
        .scene
        .items
        .iter()
        .find(|i| i.camera.is_some())
        .unwrap()
        .id;
    let select = |a: &mut Operandi, id| {
        a.run(Command::SelectItem(id));
        draw(a, &ctx, SIZE, vec![]);
    };
    select(&mut a, Some(mesh));
    click_tab(&mut a, &ctx, "Mesh", Modifiers::NONE);
    click_tab(&mut a, &ctx, "Display", CTRL);
    click_tab(&mut a, &ctx, "Tags", CTRL);
    assert_eq!(a.property_pages.picked, ["Mesh", "Display", "Tags"]);
    for id in [camera, mesh, camera] {
        select(&mut a, Some(id));
        assert_eq!(a.property_pages.picked, ["Display", "Tags"]);
    }
    // Nothing selected isn't another item: the picks wait.
    select(&mut a, None);
    select(&mut a, Some(mesh));
    assert_eq!(a.property_pages.picked, ["Display", "Tags"]);
    // None left: the first tab (UIC-101).
    click_tab(&mut a, &ctx, "Surface", Modifiers::NONE);
    select(&mut a, Some(camera));
    assert_eq!(a.property_pages.picked, [a.property_tabs()[0]]);
}

#[test]
fn each_layout_keeps_its_own_tabs() {
    let tabs: Vec<String> = ["Mesh", "Surface", "Display"].map(str::to_owned).to_vec();
    let mut pages = PropertyPages::default();
    let mut shown = String::new();
    pages.settle("Model", &mut shown, &tabs);
    pages.click(&mut shown, "Display", TabClick::Toggle);
    // A new layout starts from what was on show, then goes its own way.
    pages.settle("Paint", &mut shown, &tabs);
    assert_eq!(pages.picked, ["Mesh", "Display"]);
    pages.click(&mut shown, "Surface", TabClick::Only);
    pages.settle("Model", &mut shown, &tabs);
    assert_eq!(pages.picked, ["Mesh", "Display"]);
    pages.settle("Paint", &mut shown, &tabs);
    assert_eq!(
        (pages.picked.clone(), shown.as_str()),
        (vec!["Surface".into()], "Surface")
    );
    // Code that asks for a tab that isn't on show gets it alone.
    shown = "Display".into();
    pages.settle("Paint", &mut shown, &tabs);
    assert_eq!(pages.picked, ["Display"]);
}
