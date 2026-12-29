//! The Form Editor edits a toolbox tab as it looks (Jason, 2026-12-22):
//! the buttons inside a tab's rows are drawn, selected, changed and moved
//! where they sit (form_editor_canvas.rs, form/inline_path.rs).
use crate::form::command_form::{Form, Style};
use crate::layouts_tests::{data_root, frames, launch};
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

fn lines(f: &Form) -> Vec<String> {
    f.controls
        .iter()
        .filter_map(|c| c.command.clone())
        .collect()
}

/// A drag from `from` to `to`, a few frames on the way.
fn drag(a: &mut Operandi, ctx: &Context, from: Pos2, to: Pos2) {
    use crate::tests::{draw, pointer};
    let size = crate::layouts_tests::SIZE;
    draw(a, ctx, size, vec![Event::PointerMoved(from)]);
    draw(a, ctx, size, vec![pointer(from, true, Modifiers::NONE)]);
    for t in 1..=6 {
        let p = from + (to - from) * (t as f32 / 6.);
        draw(a, ctx, size, vec![Event::PointerMoved(p)]);
    }
    draw(a, ctx, size, vec![pointer(to, false, Modifiers::NONE)]);
    frames(a, ctx, 1);
}

/// Opening the Create tab draws its rows' buttons, each a cell of its own
/// that a click selects, and the row is named by what is in it.
#[test]
fn the_create_tab_shows_its_rows_buttons_and_a_click_selects_one() {
    let root = data_root();
    let (mut a, ctx) = app(&root);
    a.execute("layout.window hash:formEditor open:true");
    a.execute("operandi.form.select form:toolbox.create");
    frames(&mut a, &ctx, 3);
    assert_eq!(
        crate::workbench::control_name(&form(&a, "toolbox.create").controls[1]),
        "Row: Cube, Sphere, Ellipsoid…"
    );
    for cell in [
        "toolbox.create#1#0",
        "toolbox.create#1#3",
        "toolbox.create#4#1",
    ] {
        assert!(a.form_editor.rects.contains_key(cell), "{cell} drawn");
    }
    let cube = a.form_editor.rects["toolbox.create#1#0"].center();
    let size = crate::layouts_tests::SIZE;
    crate::tests::draw(&mut a, &ctx, size, vec![Event::PointerMoved(cube)]);
    for pressed in [true, false] {
        crate::tests::draw(
            &mut a,
            &ctx,
            size,
            vec![crate::tests::pointer(cube, pressed, Modifiers::NONE)],
        );
    }
    assert_eq!(
        a.form_editor.selected,
        Some(("toolbox.create#1".to_owned(), Some(0)))
    );
    frames(&mut a, &ctx, 2);
    assert!(
        a.form_editor.rects.contains_key("toolbox.create#1#0"),
        "the tab stays drawn with its button selected"
    );
}

/// A button in a row changes like any control: the user's copy of the tab
/// is saved, Undo Edit takes it back, Revert drops it.
#[test]
fn a_button_in_a_row_edits_saves_undoes_and_reverts() {
    let root = data_root();
    let (mut a, _ctx) = app(&root);
    a.execute("operandi.form.set attr:label value:Box index:0 form:toolbox.create#1");
    assert_eq!(
        form(&a, "toolbox.create#1").controls[0].label,
        "Box",
        "{}",
        a.status
    );
    assert!(a.forms.is_changed("toolbox.create"));
    let file = root
        .join("Layouts")
        .join("Forms")
        .join("toolbox.create.json");
    assert!(file.exists(), "the tab's user copy is saved");
    a.execute("operandi.workbench.undo form:toolbox.create");
    assert_eq!(form(&a, "toolbox.create#1").controls[0].label, "Cube");
    a.execute("operandi.form.set attr:label value:Box index:0 form:toolbox.create#1");
    a.execute("operandi.form.revert toolbox.create");
    assert!(!a.forms.is_changed("toolbox.create"));
    assert_eq!(form(&a, "toolbox.create#1").controls[0].label, "Cube");
}

/// A button moves from one row to another (toForm:), and the selection
/// follows it; a row can't go inside itself.
#[test]
fn a_button_moves_from_one_row_to_another() {
    let root = data_root();
    let (mut a, _ctx) = app(&root);
    a.execute("operandi.form.move from:0 to:1 form:toolbox.create#1 toForm:toolbox.create#2");
    assert_eq!(
        lines(&form(&a, "toolbox.create#1")),
        ["Sphere", "Ellipsoid", "Cone"]
    );
    assert_eq!(
        lines(&form(&a, "toolbox.create#2")),
        ["Cylinder", "Cube", "Torus", "Capsule", "Text"]
    );
    assert_eq!(
        a.form_editor.selected,
        Some(("toolbox.create#2".to_owned(), Some(1)))
    );
    // Another form is refused, and so is a row into itself.
    a.execute("operandi.form.move from:0 to:0 form:toolbox.create#1 toForm:toolbox.edit");
    assert!(a.status.contains("within one form"), "{}", a.status);
    a.execute("operandi.form.move from:1 to:0 form:toolbox.create toForm:toolbox.create#1");
    assert!(a.status.contains("inside itself"), "{}", a.status);
    assert_eq!(lines(&form(&a, "toolbox.create#1")).len(), 3);
}

/// Dragging a button on the canvas onto a button of another row moves it
/// there.
#[test]
fn dragging_a_button_onto_another_row_moves_it_there() {
    let root = data_root();
    let (mut a, ctx) = app(&root);
    a.execute("layout.window hash:formEditor open:true");
    a.execute("operandi.form.select form:toolbox.create");
    frames(&mut a, &ctx, 3);
    let cube = a.form_editor.rects["toolbox.create#1#0"].center();
    // The left half of Cylinder: Cube lands before it.
    let cylinder = a.form_editor.rects["toolbox.create#2#0"];
    drag(
        &mut a,
        &ctx,
        cube,
        cylinder.center() - vec2(cylinder.width() / 4., 0.),
    );
    assert_eq!(
        lines(&form(&a, "toolbox.create#2"))[..2],
        ["Cube".to_owned(), "Cylinder".to_owned()],
        "{}",
        a.status
    );
    assert!(!lines(&form(&a, "toolbox.create#1")).contains(&"Cube".to_owned()));
}

/// + Row adds an empty row of buttons; buttons go into it by its address.
#[test]
fn add_row_then_buttons_in_it() {
    let root = data_root();
    let (mut a, _ctx) = app(&root);
    a.execute("operandi.form.new id:toolbox.mine label:Mine");
    a.execute("operandi.form.addRow form:toolbox.mine");
    let row = form(&a, "toolbox.mine#0");
    assert_eq!(row.style, Style::Horizontal);
    a.execute("operandi.form.add line:Cube form:toolbox.mine#0");
    a.execute("operandi.form.add line:Sphere form:toolbox.mine#0");
    assert_eq!(lines(&form(&a, "toolbox.mine#0")), ["Cube", "Sphere"]);
    assert_eq!(
        a.form_editor.selected,
        Some(("toolbox.mine#0".to_owned(), Some(1))),
        "the new button is selected"
    );
    // The row is saved inside the form's own file and reads back.
    let saved =
        std::fs::read_to_string(root.join("Layouts").join("Forms").join("toolbox.mine.json"))
            .unwrap();
    let back = Form::parse(&saved).unwrap();
    assert_eq!(back.controls.len(), 1);
}

/// The canvas draws a row's grip; selecting it selects the whole row (to
/// move or delete it).
#[test]
fn a_rows_grip_selects_the_whole_row() {
    let root = data_root();
    let (mut a, ctx) = app(&root);
    a.execute("layout.window hash:formEditor open:true");
    a.execute("operandi.form.select form:toolbox.create");
    frames(&mut a, &ctx, 3);
    let grip = a.form_editor.rects["toolbox.create#2"].center();
    let size = crate::layouts_tests::SIZE;
    crate::tests::draw(&mut a, &ctx, size, vec![Event::PointerMoved(grip)]);
    for pressed in [true, false] {
        crate::tests::draw(
            &mut a,
            &ctx,
            size,
            vec![crate::tests::pointer(grip, pressed, Modifiers::NONE)],
        );
    }
    assert_eq!(
        a.form_editor.selected,
        Some(("toolbox.create".to_owned(), Some(2)))
    );
    a.execute("operandi.form.delete index:2 form:toolbox.create");
    assert!(
        !crate::workbench::control_name(&form(&a, "toolbox.create").controls[2])
            .contains("Cylinder"),
        "the row went"
    );
}

/// A narrow window: the canvas gives up its spare room first, then the
/// Library, so the Inspector keeps its width (Mac checks, 2026-12-22).
#[test]
fn a_narrow_window_keeps_room_for_the_canvas() {
    // Wide: the columns keep the widths they'd like.
    assert_eq!(Operandi::side_widths(1200., 250., 340.), (250., 340.));
    // Jason's 790 pt window: the Inspector keeps its 340, the Library
    // gives way, the canvas keeps room for a toolbox column.
    let (l, r) = Operandi::side_widths(774., 190., 340.);
    assert_eq!(r, 340.);
    assert!(774. - l - r >= 280., "{l} {r}");
    // 500 pt: both shrink, the Library to its floor.
    let (l, r) = Operandi::side_widths(484., 190., 340.);
    assert_eq!(l, 120.);
    assert!((120. ..340.).contains(&r), "{r}");
}
