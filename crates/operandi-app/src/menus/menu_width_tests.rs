//! Renamed menu entries stay on one line. A menu remembers its size, so
//! entries given longer names after it had been open wrapped inside the
//! old width (a Japanese user's System menu, 2026-12-29).
use crate::layouts_tests::{SIZE, data_root, frames, launch};
use crate::tests::draw;
use crate::*;

const LONG: &str = "選択したポリゴンの境界エッジを滑らかに面取りして割り当てる";

struct Text {
    text: String,
    rows: usize,
    rect: Rect,
}

fn collect(shape: &egui::Shape, out: &mut Vec<Text>) {
    match shape {
        egui::Shape::Text(t) => out.push(Text {
            text: t.galley.text().to_owned(),
            rows: t.galley.rows.len(),
            rect: t.visual_bounding_rect(),
        }),
        egui::Shape::Vec(shapes) => shapes.iter().for_each(|s| collect(s, out)),
        _ => {}
    }
}

fn app() -> (Operandi, Context) {
    let ctx = Context::default();
    let mut a = launch(&data_root(), &ctx);
    a.load_palettes();
    a.load_form_groups();
    frames(&mut a, &ctx, 2);
    (a, ctx)
}

fn texts(a: &mut Operandi, ctx: &Context) -> Vec<Text> {
    frames(a, ctx, 3);
    let mut out = Vec::new();
    for s in &draw(a, ctx, SIZE, vec![]).shapes {
        collect(&s.shape, &mut out);
    }
    out
}

fn point_at(a: &mut Operandi, ctx: &Context, label: &str) -> Pos2 {
    let pos = texts(a, ctx)
        .iter()
        .find(|t| t.text == label)
        .unwrap_or_else(|| panic!("no {label} on screen"))
        .rect
        .center();
    draw(a, ctx, SIZE, vec![Event::PointerMoved(pos)]);
    pos
}

fn click(a: &mut Operandi, ctx: &Context, label: &str) {
    let pos = point_at(a, ctx, label);
    for pressed in [true, false] {
        draw(
            a,
            ctx,
            SIZE,
            vec![Event::PointerButton {
                pos,
                button: PointerButton::Primary,
                pressed,
                modifiers: Modifiers::NONE,
            }],
        );
    }
}

fn rename(a: &mut Operandi, form: &str, index: usize) {
    a.execute(&format!(
        "operandi.form.set attr:label value:{LONG} index:{index} form:{form}"
    ));
}

fn assert_one_line(a: &mut Operandi, ctx: &Context) {
    let found = texts(a, ctx);
    let named: Vec<_> = found.iter().filter(|t| t.text.contains(LONG)).collect();
    assert!(
        !named.is_empty(),
        "the renamed entry is drawn: {}",
        a.status
    );
    for t in named {
        assert_eq!(t.rows, 1, "{} wraps", t.text);
        assert!(t.rect.right() <= SIZE.x, "{} runs off the window", t.text);
    }
}

#[test]
fn an_entry_renamed_after_the_menu_was_open_stays_on_one_line() {
    let (mut a, ctx) = app();
    click(&mut a, &ctx, "System");
    assert!(
        texts(&mut a, &ctx)
            .iter()
            .any(|t| t.text == "Script Console")
    );
    click(&mut a, &ctx, "System");
    rename(&mut a, "menu.system", 0);
    click(&mut a, &ctx, "System");
    assert_one_line(&mut a, &ctx);
}

#[test]
fn a_submenus_renamed_entry_stays_on_one_line() {
    let (mut a, ctx) = app();
    click(&mut a, &ctx, "Item");
    point_at(&mut a, &ctx, "Transform");
    assert!(
        texts(&mut a, &ctx)
            .iter()
            .any(|t| t.text == "Reset Position")
    );
    click(&mut a, &ctx, "Item");
    rename(&mut a, "menu.item.transform", 0);
    click(&mut a, &ctx, "Item");
    point_at(&mut a, &ctx, "Transform");
    assert_one_line(&mut a, &ctx);
}
