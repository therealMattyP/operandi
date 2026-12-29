//! Copy from Screen (form_editor_copy.rs, Jason 2026-12-22): with it on,
//! a click on a toolbox button copies that button into the form being
//! built instead of running it.
use crate::form::command_form::Form;
use crate::layouts_tests::{data_root, frames, launch};
use crate::tests::{draw, pointer};
use crate::*;
use std::path::Path;

fn app(root: &Path) -> (Operandi, Context) {
    let ctx = Context::default();
    let mut a = launch(root, &ctx);
    a.load_palettes();
    a.load_form_groups();
    frames(&mut a, &ctx, 2);
    (a, ctx)
}

fn form(a: &Operandi, id: &str) -> Form {
    a.forms.get(id).cloned().unwrap()
}

/// A real click at `p`.
fn click(a: &mut Operandi, ctx: &Context, p: Pos2) {
    let size = crate::layouts_tests::SIZE;
    draw(a, ctx, size, vec![Event::PointerMoved(p)]);
    draw(
        a,
        ctx,
        size,
        vec![
            pointer(p, true, Modifiers::NONE),
            pointer(p, false, Modifiers::NONE),
        ],
    );
    frames(a, ctx, 1);
}

/// The first toolbox button on screen with its line.
fn some_toolbox_button(a: &Operandi, skip: &[String]) -> (String, Rect) {
    let mine = ["operandi.", "layout.", "app."];
    a.form_rects
        .iter()
        .filter(|(line, _)| !mine.iter().any(|p| line.starts_with(p)) && !skip.contains(line))
        .find(|(_, r)| r.width() > 10. && r.height() > 10.)
        .map(|(l, r)| (l.clone(), *r))
        .expect("a toolbox button")
}

/// Copy From Screen (in the Button pop-up), then two toolbox clicks: both buttons
/// land in the row, in order, wearing the original's icon and label;
/// nothing ran; Esc stops.
#[test]
fn clicking_toolbox_buttons_copies_them_into_the_row() {
    let root = data_root();
    let (mut a, ctx) = app(&root);
    a.execute("operandi.form.new id:toolbox.mine label:Mine");
    a.execute("operandi.form.addRow form:toolbox.mine");
    a.execute("operandi.form.copyButton form:toolbox.mine#0 index:0 on:true");
    assert!(a.form_copying());
    frames(&mut a, &ctx, 2);
    let (first, at) = some_toolbox_button(&a, &[]);
    let before = a.editor.session.live.clone().map(|l| l.tool);
    click(&mut a, &ctx, at.center());
    let row = form(&a, "toolbox.mine#0");
    assert_eq!(row.controls.len(), 1, "{}", a.status);
    let copy = &row.controls[0];
    assert_eq!(copy.command.as_deref(), Some(first.as_str()));
    let original = a
        .forms
        .ids()
        .into_iter()
        .filter_map(|id| a.forms.get(id))
        .flat_map(|f| f.controls.iter())
        .find(|c| c.command.as_deref() == Some(first.as_str()))
        .cloned();
    if let Some(o) = original {
        assert_eq!(copy.icon, o.icon);
        assert_eq!(copy.label, o.label);
    }
    assert_eq!(
        a.editor.session.live.clone().map(|l| l.tool),
        before,
        "the clicked button didn't run"
    );
    assert!(a.form_copying(), "still copying");
    frames(&mut a, &ctx, 1);
    let (second, at) = some_toolbox_button(&a, std::slice::from_ref(&first));
    click(&mut a, &ctx, at.center());
    let lines: Vec<String> = form(&a, "toolbox.mine#0")
        .controls
        .iter()
        .filter_map(|c| c.command.clone())
        .collect();
    assert_eq!(lines, [first, second]);
    let size = crate::layouts_tests::SIZE;
    draw(
        &mut a,
        &ctx,
        size,
        vec![Event::Key {
            key: Key::Escape,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::NONE,
        }],
    );
    assert!(!a.form_copying(), "Esc stops");
}

/// Turned off, a click runs the button as usual and copies nothing.
#[test]
fn off_it_copies_nothing() {
    let root = data_root();
    let (mut a, ctx) = app(&root);
    a.execute("operandi.form.new id:toolbox.mine label:Mine");
    a.execute("operandi.form.copyButton form:toolbox.mine on:true");
    a.execute("operandi.form.copyButton on:false form:toolbox.mine");
    frames(&mut a, &ctx, 2);
    let (_, at) = some_toolbox_button(&a, &[]);
    click(&mut a, &ctx, at.center());
    assert!(form(&a, "toolbox.mine").controls.is_empty());
}
