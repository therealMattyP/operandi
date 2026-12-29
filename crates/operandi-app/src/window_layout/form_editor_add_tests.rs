//! Where the Form Editor's Add buttons put things (Jason, 2026-12-22: "I
//! hit + button and it adds the button below the row"): into a selected
//! row, at the end of a selected section, beside a selected button.
use crate::form::command_form::Form;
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

/// Add with what the Add row would use now.
fn add(a: &mut Operandi, line: &str) {
    let shown = form(a, "toolbox.mine");
    let (target, at) = a.form_add_target(&shown);
    a.execute(&format!(
        "operandi.form.add line:{line} index:{at} form:{}",
        target.id
    ));
}

/// A new row is selected, and the Add buttons fill it; each new button
/// is selected so the next one goes beside it.
#[test]
fn plus_button_fills_the_selected_row() {
    let root = data_root();
    let (mut a, _ctx) = app(&root);
    a.execute("operandi.form.new id:toolbox.mine label:Mine");
    a.execute("operandi.form.addRow form:toolbox.mine");
    assert_eq!(
        a.form_editor.selected,
        Some(("toolbox.mine".to_owned(), Some(0))),
        "the row is selected"
    );
    add(&mut a, "Cube");
    add(&mut a, "Sphere");
    assert_eq!(lines(&form(&a, "toolbox.mine#0")), ["Cube", "Sphere"]);
    assert_eq!(
        form(&a, "toolbox.mine").controls.len(),
        1,
        "nothing below the row"
    );
    // Select the whole row again: + Button adds at its end.
    a.form_editor.selected = Some(("toolbox.mine".to_owned(), Some(0)));
    add(&mut a, "Cylinder");
    assert_eq!(
        lines(&form(&a, "toolbox.mine#0")),
        ["Cube", "Sphere", "Cylinder"]
    );
}

/// A section title selected: the button goes at the end of that section,
/// not straight under the title; a button selected: right after it.
#[test]
fn plus_button_goes_to_the_end_of_a_section_or_beside_a_button() {
    let root = data_root();
    let (mut a, _ctx) = app(&root);
    a.execute("operandi.form.new id:toolbox.mine label:Mine");
    a.execute("operandi.form.addDivider label:One form:toolbox.mine");
    a.execute("operandi.form.add line:Cube form:toolbox.mine");
    a.execute("operandi.form.addDivider label:Two form:toolbox.mine");
    a.execute("operandi.form.add line:Sphere form:toolbox.mine");
    a.form_editor.selected = Some(("toolbox.mine".to_owned(), Some(0)));
    add(&mut a, "Cone");
    assert_eq!(lines(&form(&a, "toolbox.mine")), ["Cube", "Cone", "Sphere"]);
    // Cone is selected now: the next goes right after it.
    add(&mut a, "Torus");
    assert_eq!(
        lines(&form(&a, "toolbox.mine")),
        ["Cube", "Cone", "Torus", "Sphere"]
    );
    // Nothing selected in it: the end of the form.
    a.form_editor.selected = Some(("toolbox.mine".to_owned(), None));
    add(&mut a, "Tube");
    assert_eq!(lines(&form(&a, "toolbox.mine")).last().unwrap(), "Tube");
}

/// A button dragged onto an empty row lands in it.
#[test]
fn a_button_dropped_on_an_empty_row_lands_in_it() {
    use crate::tests::{draw, pointer};
    let root = data_root();
    let (mut a, ctx) = app(&root);
    a.execute("operandi.form.new id:toolbox.mine label:Mine");
    a.execute("operandi.form.add line:Cube form:toolbox.mine");
    a.execute("operandi.form.addRow form:toolbox.mine");
    a.execute("layout.window hash:formEditor open:true");
    a.form_editor.selected = Some(("toolbox.mine".to_owned(), None));
    frames(&mut a, &ctx, 3);
    let cube = a.form_editor.rects["toolbox.mine#0"].center();
    let grip = a.form_editor.rects["toolbox.mine#1"];
    // Into the row's empty space, right of its + button.
    let into = grip.right_center() + vec2(120., 0.);
    let size = crate::layouts_tests::SIZE;
    draw(&mut a, &ctx, size, vec![Event::PointerMoved(cube)]);
    draw(
        &mut a,
        &ctx,
        size,
        vec![pointer(cube, true, Modifiers::NONE)],
    );
    for t in 1..=6 {
        let p = cube + (into - cube) * (t as f32 / 6.);
        draw(&mut a, &ctx, size, vec![Event::PointerMoved(p)]);
    }
    draw(
        &mut a,
        &ctx,
        size,
        vec![pointer(into, false, Modifiers::NONE)],
    );
    frames(&mut a, &ctx, 1);
    let mine = form(&a, "toolbox.mine");
    assert_eq!(mine.controls.len(), 1, "{}", a.status);
    assert_eq!(lines(&form(&a, "toolbox.mine#0")), ["Cube"]);
}

/// One real click at `p`.
fn click(a: &mut Operandi, ctx: &Context, p: Pos2) {
    use crate::tests::{draw, pointer};
    let size = crate::layouts_tests::SIZE;
    draw(a, ctx, size, vec![Event::PointerMoved(p)]);
    draw(a, ctx, size, vec![pointer(p, true, Modifiers::NONE)]);
    draw(a, ctx, size, vec![pointer(p, false, Modifiers::NONE)]);
    frames(a, ctx, 1);
}

/// Browse Icons stays open when its search field is clicked and typed
/// in (Jason, 2026-12-22: "when you click in the search field the window
/// disappears"), is roomy, and a pick sets the icon and closes it.
#[test]
fn browse_icons_stays_open_while_searching() {
    use crate::tests::draw;
    let root = data_root();
    let (mut a, ctx) = app(&root);
    a.execute("operandi.form.new id:toolbox.mine label:Mine");
    a.execute("operandi.form.add line:Cube form:toolbox.mine");
    a.execute("layout.window hash:formEditor open:true");
    a.form_editor.selected = Some(("toolbox.mine".to_owned(), Some(0)));
    frames(&mut a, &ctx, 3);
    let swatch = a.form_editor.rects["Browse Icons"].center();
    click(&mut a, &ctx, swatch);
    assert!(egui::Popup::is_any_open(&ctx), "opened");
    let search = a.form_editor.rects["Browse Icons search"];
    assert!(search.width() >= 400., "roomy: {search:?}");
    click(&mut a, &ctx, search.center());
    assert!(
        egui::Popup::is_any_open(&ctx),
        "a click in the search keeps it"
    );
    let size = crate::layouts_tests::SIZE;
    draw(&mut a, &ctx, size, vec![Event::Text("cube".into())]);
    frames(&mut a, &ctx, 1);
    assert_eq!(a.form_editor.icon_search, "cube");
    assert!(egui::Popup::is_any_open(&ctx), "typing keeps it");
    // A click outside it (on the canvas) closes it.
    let cell = a.form_editor.rects["toolbox.mine#0"].center();
    click(&mut a, &ctx, cell);
    assert!(!egui::Popup::is_any_open(&ctx));
}

/// Building a small toolbox from nothing, the way the Add row does it:
/// a row filled with + Button, a section after it (not inside the row),
/// a second row, an icon, then a tab of the Model set that draws.
#[test]
fn a_small_toolbox_from_scratch() {
    use crate::form::command_form::{self as cf, Item};
    let root = data_root();
    let (mut a, _ctx) = app(&root);
    a.form_editor_make(crate::form_editor::NewKind::Toolbox, "Mine");
    a.execute("operandi.form.addRow form:toolbox.mine");
    add(&mut a, "Cube");
    add(&mut a, "Sphere");
    // + Section while a row's button is selected goes after the row.
    let (target, at) = a.form_add_target(&form(&a, "toolbox.mine"));
    assert_eq!(target.id, "toolbox.mine#0");
    let (outer, i) = crate::form::inline_path::parent(&target.id).unwrap();
    a.execute(&format!(
        "operandi.form.addDivider label:Edit index:{} form:{outer}",
        i + 1
    ));
    let _ = at;
    a.execute("operandi.form.addRow index:2 form:toolbox.mine");
    add(&mut a, "Bevel");
    a.execute("operandi.form.setIcon index:0 name:cube form:toolbox.mine#0");
    let mine = form(&a, "toolbox.mine");
    assert_eq!(mine.controls.len(), 3, "row, section, row");
    assert_eq!(mine.controls[1].divider.as_deref(), Some("Edit"));
    assert_eq!(lines(&form(&a, "toolbox.mine#2")), ["Bevel"]);
    a.execute("operandi.toolbox.addTab form:toolbox.mine set:Model");
    let plan = cf::plan(&a.forms, "toolbox.mine", a.form_level(), &|l| {
        a.line_enabled(l)
    });
    let rows = plan.iter().filter(|i| matches!(i, Item::Row(..))).count();
    assert_eq!(rows, 2, "{plan:?}");
    assert_eq!(a.shown_category(), Some(crate::toolbox::Category::User(0)));
}

/// Typed text and Enter.
fn type_line(a: &mut Operandi, ctx: &Context, text: &str) {
    let size = crate::layouts_tests::SIZE;
    crate::tests::draw(a, ctx, size, vec![Event::Text(text.into())]);
    crate::tests::draw(
        a,
        ctx,
        size,
        vec![Event::Key {
            key: Key::Enter,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::NONE,
        }],
    );
    frames(a, ctx, 2);
}

/// A Dynamic Toolbox's groups are drawn open (no double-click to get
/// in); a group's + Row adds a row; the row's + stays at its end however
/// many buttons it holds (Jason, 2026-12-22: "I can add one tool to a
/// row and then the + button disappears").
#[test]
fn groups_draw_open_and_a_rows_plus_stays() {
    let root = data_root();
    let (mut a, ctx) = app(&root);
    a.form_editor_make(crate::form_editor::NewKind::Dynamic, "Mine");
    a.execute("layout.window hash:formEditor open:true");
    frames(&mut a, &ctx, 3);
    let add_row = a.form_editor.rects["toolbox.mine#0 + Row"].center();
    click(&mut a, &ctx, add_row);
    let group = form(&a, "toolbox.mine#0");
    assert_eq!(group.controls.len(), 2, "{}", a.status);
    let row = "toolbox.mine#0#1";
    for (n, line) in ["Cube", "Sphere", "Cone"].into_iter().enumerate() {
        frames(&mut a, &ctx, 1);
        let plus = a.form_editor.rects[&format!("{row} +")].center();
        click(&mut a, &ctx, plus);
        // The field takes typing as soon as the pop-up opens.
        type_line(&mut a, &ctx, line);
        assert_eq!(lines(&form(&a, row)).len(), n + 1, "{}", a.status);
    }
    assert_eq!(lines(&form(&a, row)), ["Cube", "Sphere", "Cone"]);
    // The canvas still shows the whole toolbox, not the group alone.
    assert_eq!(a.canvas_form_id_for_test(row), "toolbox.mine");
}

/// A group's link to the shared Vertex tab becomes a copy of its own, so
/// changing it leaves the Vertex tab alone (Jason, 2026-12-22).
#[test]
fn make_my_own_copy_unlinks_a_shared_tab() {
    let root = data_root();
    let (mut a, _ctx) = app(&root);
    a.form_editor_make(crate::form_editor::NewKind::Dynamic, "Mine");
    let vertex = form(&a, "toolbox.vertex");
    a.execute("operandi.form.makeCopy form:toolbox.mine#0 index:0");
    let copy = form(&a, "toolbox.mine#0#0");
    assert_eq!(copy.controls, vertex.controls, "{}", a.status);
    a.execute("operandi.form.delete index:0 form:toolbox.mine#0#0");
    assert_eq!(
        form(&a, "toolbox.vertex"),
        vertex,
        "the shared tab is untouched"
    );
    assert!(!a.forms.is_changed("toolbox.vertex"));
    // Not a link: an error, nothing changes.
    let before = form(&a, "toolbox.mine");
    a.execute("operandi.form.makeCopy form:toolbox.mine#0 index:0");
    assert_eq!(form(&a, "toolbox.mine"), before);
}

/// Assign Key opens the Input Map on the button's own command, waiting
/// for keys (the Shortcut field never set one; Jason, 2026-12-22).
#[test]
fn assign_key_records_for_the_buttons_line() {
    let root = data_root();
    let (mut a, _ctx) = app(&root);
    a.form_editor_make(crate::form_editor::NewKind::Toolbox, "Mine");
    a.execute("operandi.form.add form:toolbox.mine line:poly.bevel");
    a.execute("operandi.form.assignKey form:toolbox.mine index:0");
    assert!(a.show_bindings, "{}", a.status);
    assert_eq!(a.input_map_ui.search, "poly.bevel");
    assert!(
        matches!(&a.input_map_ui.recording, Some(crate::input_map_editor::Recording::Action(l)) if l == "poly.bevel"),
        "{}",
        a.status
    );
    // A row or divider isn't a button: an error.
    a.execute("operandi.form.addRow form:toolbox.mine");
    a.execute("operandi.form.assignKey form:toolbox.mine index:1");
    assert!(a.status.contains("isn't a button"), "{}", a.status);
}

/// Long enough to need several lines in the Inspector.
const LONG_LINE: &str = "tool.set poly.bevel on; tool.attr poly.bevel inset 0.25; tool.attr poly.bevel shift 0.5; tool.attr poly.bevel segments 4";

/// The command box shows a whole long command, wrapped, at the
/// Inspector's full width (#2777). Enter sets it, Esc keeps the old one
/// (UIC-51), and a pasted line break doesn't split it.
#[test]
fn the_command_box_shows_a_long_command_whole() {
    use crate::tests::{draw, key};
    let root = data_root();
    let (mut a, ctx) = app(&root);
    a.execute("operandi.form.new id:toolbox.mine label:Mine");
    a.execute("operandi.form.add line:Cube form:toolbox.mine");
    a.execute("layout.window hash:formEditor open:true");
    a.form_editor.selected = Some(("toolbox.mine".to_owned(), Some(0)));
    frames(&mut a, &ctx, 3);
    let short = a.form_editor.rects["Command"];
    assert!(short.width() >= 280., "full width: {short:?}");
    let size = crate::layouts_tests::SIZE;
    click(&mut a, &ctx, short.center());
    let pasted = LONG_LINE.replace("; ", ";\n");
    draw(&mut a, &ctx, size, vec![Event::Paste(pasted)]);
    frames(&mut a, &ctx, 2);
    let long = a.form_editor.rects["Command"];
    assert!(long.height() > short.height(), "grows: {long:?}");
    assert!(long.width() <= short.width() + 1., "wraps: {long:?}");
    draw(&mut a, &ctx, size, vec![key(Key::Enter)]);
    frames(&mut a, &ctx, 2);
    let set = lines(&form(&a, "toolbox.mine"));
    assert_eq!(set.len(), 1);
    assert!(!set[0].contains('\n'), "one line: {set:?}");
    assert!(set[0].contains("segments 4"), "{set:?}");
    // Still shown whole once set.
    let kept = a.form_editor.rects["Command"];
    assert!(kept.height() > short.height(), "{kept:?}");
    click(&mut a, &ctx, kept.center());
    draw(&mut a, &ctx, size, vec![Event::Text("zzz".into())]);
    draw(&mut a, &ctx, size, vec![key(Key::Escape)]);
    frames(&mut a, &ctx, 2);
    assert_eq!(lines(&form(&a, "toolbox.mine")), set, "Esc keeps it");
}

/// + Button…'s box is roomy and grows with a long command too (#2777).
#[test]
fn the_add_button_box_grows_with_a_long_command() {
    use crate::tests::draw;
    let root = data_root();
    let (mut a, ctx) = app(&root);
    a.form_editor_make(crate::form_editor::NewKind::Dynamic, "Mine");
    a.execute("operandi.form.addRow form:toolbox.mine#0");
    a.execute("layout.window hash:formEditor open:true");
    frames(&mut a, &ctx, 3);
    let plus = a.form_editor.rects["toolbox.mine#0#1 +"].center();
    click(&mut a, &ctx, plus);
    let short = a.form_editor.rects["Add line"];
    assert!(short.width() >= 400., "roomy: {short:?}");
    let size = crate::layouts_tests::SIZE;
    let typed = Event::Text(LONG_LINE.repeat(2));
    draw(&mut a, &ctx, size, vec![typed]);
    frames(&mut a, &ctx, 2);
    let long = a.form_editor.rects["Add line"];
    assert!(long.height() > short.height(), "grows: {long:?}");
}
