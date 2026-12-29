//! Long names in the Form Editor stay on one line. A Japanese user saw
//! them wrap onto a second line while editing a form (2026-12-29).
use crate::layouts_tests::{SIZE, data_root, frames, launch};
use crate::tests::draw;
use crate::*;

/// Far too long for any button; Japanese has no spaces to break at.
const LONG: &str = "選択したポリゴンの境界エッジを滑らかに面取りして新しいマテリアルを割り当てるための長い名前のボタンです選択したポリゴンの境界エッジを滑らかに面取りして新しいマテリアルを割り当てるための長い名前のボタンです";

fn app() -> (Operandi, Context) {
    let ctx = Context::default();
    let mut a = launch(&data_root(), &ctx);
    a.load_palettes();
    a.load_form_groups();
    a.execute("layout.window hash:formEditor open:true");
    frames(&mut a, &ctx, 2);
    (a, ctx)
}

fn texts(shape: &egui::Shape, out: &mut Vec<(String, usize)>) {
    match shape {
        egui::Shape::Text(t) => out.push((t.galley.text().to_owned(), t.galley.rows.len())),
        egui::Shape::Vec(shapes) => shapes.iter().for_each(|s| texts(s, out)),
        _ => {}
    }
}

/// Every name on screen that holds the start of `LONG`, with its line
/// count. The orange notes on shared forms are sentences, so they wrap.
fn long_texts(a: &mut Operandi, ctx: &Context) -> Vec<(String, usize)> {
    frames(a, ctx, 3);
    let mut out = Vec::new();
    for s in &draw(a, ctx, SIZE, vec![]).shapes {
        texts(&s.shape, &mut out);
    }
    let start: String = LONG.chars().take(3).collect();
    let note = |t: &str| t.starts_with("A link to") || t.starts_with("Shared:");
    out.retain(|(t, _)| t.contains(&start) && !note(t));
    out
}

fn assert_one_line(a: &mut Operandi, ctx: &Context, what: &str) {
    let found = long_texts(a, ctx);
    assert!(!found.is_empty(), "{what}: the name is drawn");
    let wrapped: Vec<_> = found.iter().filter(|(_, rows)| *rows > 1).collect();
    assert!(wrapped.is_empty(), "{what} wraps: {wrapped:?}");
}

#[test]
fn a_pies_long_names_stay_on_one_line() {
    let (mut a, ctx) = app();
    a.execute(&format!(
        "operandi.form.new id:pie.mine label:{LONG} style:pie"
    ));
    a.execute(&format!(
        "operandi.form.slot index:2 line:Cube label:{LONG} form:pie.mine"
    ));
    a.execute("operandi.form.select form:pie.mine index:2");
    assert_one_line(&mut a, &ctx, "pie");
}

#[test]
fn a_forms_long_name_stays_on_one_line() {
    let (mut a, ctx) = app();
    a.execute(&format!("operandi.form.new id:toolbox.mine label:{LONG}"));
    a.execute("operandi.form.select form:toolbox.mine");
    assert_one_line(&mut a, &ctx, "form");
}

#[test]
fn a_buttons_long_name_stays_on_one_line_in_every_look() {
    for toggle in ["", "Checkbox", "Toggle Button"] {
        for command in ["Cube", "operandi.form.find"] {
            let (mut a, ctx) = app();
            a.execute("operandi.form.new id:toolbox.mine label:Mine");
            a.execute(&format!(
                "operandi.form.add line:{command} label:{LONG} form:toolbox.mine"
            ));
            if !toggle.is_empty() {
                a.execute(&format!(
                    "operandi.form.set attr:toggle value:{{{toggle}}} index:0 form:toolbox.mine"
                ));
            }
            a.execute(&format!(
                "operandi.form.addDivider label:{LONG} form:toolbox.mine"
            ));
            a.execute("operandi.form.select form:toolbox.mine index:0");
            for preview in [false, true] {
                a.form_editor.preview = preview;
                let what = format!("{command} as {toggle:?}, Try It {preview}");
                assert_one_line(&mut a, &ctx, &what);
            }
        }
    }
}

/// A sub-form with a long name: placed, selected (the Inspector's Opens
/// button) and opened (the path above the drawing).
#[test]
fn a_sub_forms_long_name_stays_on_one_line() {
    let (mut a, ctx) = app();
    a.execute("operandi.form.new id:toolbox.mine label:Mine");
    a.execute(&format!("operandi.form.new id:toolbox.sub label:{LONG}"));
    a.execute("operandi.form.addForm sub:toolbox.sub form:toolbox.mine");
    a.execute("operandi.form.select form:toolbox.mine index:0");
    assert_one_line(&mut a, &ctx, "sub-form selected");
    a.execute("operandi.form.select form:toolbox.sub");
    assert_one_line(&mut a, &ctx, "sub-form opened");
}

/// A slot grows away from the centre for a longer label, as the open pie's
/// buttons do, and shows it whole while there's room.
#[test]
fn a_pie_slot_widens_for_its_label() {
    let (mut a, ctx) = app();
    a.execute("operandi.form.new id:pie.mine label:Mine style:pie");
    a.execute("operandi.form.slot index:2 line:Cube label:Cube form:pie.mine");
    a.execute("operandi.form.select form:pie.mine index:2");
    frames(&mut a, &ctx, 3);
    let short = a.form_editor.rects["pie.mine@2"];
    let label = "マテリアルを割り当てるための長い名前";
    a.execute(&format!(
        "operandi.form.slot index:2 line:Cube label:{label} form:pie.mine"
    ));
    frames(&mut a, &ctx, 3);
    let long = a.form_editor.rects["pie.mine@2"];
    assert!(long.width() > short.width() + 10., "{short:?} -> {long:?}");
    let mut out = Vec::new();
    for s in &draw(&mut a, &ctx, SIZE, vec![]).shapes {
        texts(&s.shape, &mut out);
    }
    assert!(out.contains(&(label.to_owned(), 1)), "whole, on one line");
}

/// The Library's group heading, and the Inspector's Group choice.
#[test]
fn a_groups_long_name_stays_on_one_line() {
    let (mut a, ctx) = app();
    a.execute(&format!("operandi.form.newGroup name:{LONG}"));
    a.execute(&format!(
        "operandi.form.new id:toolbox.mine label:Mine group:{LONG}"
    ));
    a.execute("operandi.form.select form:toolbox.mine");
    assert_one_line(&mut a, &ctx, "group");
}
