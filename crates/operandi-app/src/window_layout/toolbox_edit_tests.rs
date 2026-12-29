//! Editing a Dynamic Toolbox in place, and the panel a workbench is
//! edited in (toolbox_edit.rs, Jason 2026-12-24).
use crate::form::command_form::{Control, Form, FormRef};
use crate::form_editor::dynamic::{OPEN_LINE, SHIPPED};
use crate::layouts_tests::{data_root, frames, launch};
use crate::panel_popover::PopPanel;
use crate::tests::{draw, key, pointer};
use crate::toolbox::{Category, ToolSet};
use crate::window_layout::toolbox_edit::{ADD_THIS, EDIT_PENCIL};
use crate::workbench::TOOLBOX_WORKBENCH;
use crate::*;
use std::path::Path;

/// Tall enough for every tab's tools to be on screen.
const SIZE: Vec2 = vec2(1440., 1400.);
const TABS: [&str; 3] = ["toolbox.vertex", "toolbox.edge", "toolbox.polygon"];

fn app(root: &Path) -> (Operandi, Context) {
    let ctx = Context::default();
    let mut a = launch(root, &ctx);
    draw(&mut a, &ctx, SIZE, vec![]);
    a.run(Command::Mode(Mode::Edge));
    draw(
        &mut a,
        &ctx,
        SIZE,
        vec![Event::PointerMoved(pos2(700., 200.))],
    );
    (a, ctx)
}

fn step(a: &mut Operandi, ctx: &Context) {
    for _ in 0..2 {
        draw(a, ctx, SIZE, vec![]);
    }
}

fn click(a: &mut Operandi, ctx: &Context, at: Pos2) {
    draw(a, ctx, SIZE, vec![Event::PointerMoved(at)]);
    for pressed in [true, false] {
        draw(a, ctx, SIZE, vec![pointer(at, pressed, Modifiers::NONE)]);
    }
    step(a, ctx);
}

/// Group `i` of the shipped Dynamic Toolbox as saved.
fn group(a: &Operandi, i: usize) -> Form {
    match &a.forms.get(SHIPPED).unwrap().controls[i].form {
        Some(FormRef::Inline(g)) => g.as_ref().clone(),
        other => panic!("not a group: {other:?}"),
    }
}

fn commands(f: &Form) -> Vec<String> {
    f.controls
        .iter()
        .filter_map(|c| c.command.clone())
        .collect()
}

fn popped(a: &Operandi, id: &str) -> bool {
    a.panel_popover_open(&PopPanel::Form(id.into()))
}

/// The title strip's pencil sits opposite the pin circle, pins the toolbox and shows a row per tool of the current mode; just
/// looking changes nothing.
#[test]
fn edit_toolbox_lists_the_current_modes_tools() {
    let root = data_root();
    let (mut a, ctx) = app(&root);
    a.execute(OPEN_LINE);
    step(&mut a, &ctx);
    let button = a.toolbox_rects[EDIT_PENCIL].center();
    let panel = a.panel_popovers.active.as_ref().unwrap().rect.unwrap();
    assert!(button.x < panel.left() + 24. && button.y < panel.top() + 24.);
    click(&mut a, &ctx, button);
    assert_eq!(a.workbench.editing.as_deref(), Some(SHIPPED));
    assert!(a.panel_popovers.active.as_ref().unwrap().pinned);
    let edge = a.forms.get("toolbox.edge").unwrap().controls.len();
    let rows = |a: &Operandi, g: usize| {
        let start = format!("{SHIPPED}#{g}#");
        a.workbench
            .rects
            .keys()
            .filter(|k| k.starts_with(&start))
            .count()
    };
    assert_eq!(rows(&a, 1), edge);
    a.run(Command::Mode(Mode::Vertex));
    step(&mut a, &ctx);
    assert_eq!(rows(&a, 1), 0, "the rows follow the mode");
    assert!(rows(&a, 0) > 0);
    assert!(!a.forms.is_changed(SHIPPED), "looking changes nothing");
    let button = a.toolbox_rects[EDIT_PENCIL].center();
    click(&mut a, &ctx, button);
    assert!(a.workbench.editing.is_none(), "a second click stops");
    assert!(popped(&a, SHIPPED), "and leaves it open");
}

/// Every kind of edit stays in the toolbox: the tabs it links, and its
/// other modes, keep what they had.
#[test]
fn edits_never_reach_the_linked_tabs() {
    let root = data_root();
    let (mut a, ctx) = app(&root);
    let tabs = TABS.map(|t| a.forms.get(t).cloned().unwrap());
    let before = commands(&tabs[1]);
    a.execute(&format!("operandi.workbench.edit form:{SHIPPED}"));
    step(&mut a, &ctx);
    assert!(popped(&a, SHIPPED), "the command opens it");
    // Row 1 is the first tool: row 0 is the section's header.
    a.execute(&format!(
        "operandi.workbench.delete index:1 form:{SHIPPED}#1"
    ));
    assert_eq!(commands(&group(&a, 1)), before[1..], "{}", a.status);
    a.execute(&format!(
        "operandi.workbench.move from:2 to:1 form:{SHIPPED}#1"
    ));
    a.execute(&format!(
        "operandi.workbench.set index:1 attr:label value:{{My Tool}} form:{SHIPPED}#1"
    ));
    assert_eq!(group(&a, 1).controls[1].label, "My Tool");
    assert_eq!(group(&a, 1).controls[1].command.as_ref(), Some(&before[2]));
    a.execute("operandi.workbench.add {Select All}");
    assert_eq!(
        commands(&group(&a, 1)).last().map(String::as_str),
        Some("Select All")
    );
    for (id, tab) in TABS.iter().zip(&tabs) {
        assert_eq!(a.forms.get(id), Some(tab), "{id}");
        assert!(!a.forms.is_changed(id), "{id}");
    }
    let link = |c: &Control| matches!(&c.form, Some(FormRef::Id(id)) if id == TABS[0]);
    assert!(link(&group(&a, 0).controls[0]), "Vertices still follows");
    // It draws its own list now, and keeps it after a restart.
    step(&mut a, &ctx);
    let saved = group(&a, 1);
    let (mut a, _ctx) = app(&root);
    assert_eq!(group(&a, 1), saved);
    // Undo is this session's; Revert brings the shipped one back.
    a.execute(&format!("operandi.form.revert {SHIPPED}"));
    assert_eq!(a.forms.get(SHIPPED), a.forms.shipped(SHIPPED));
}

/// Undo Edit takes the last edit back, all the way to the link.
#[test]
fn undo_edit_goes_back_to_the_link() {
    let root = data_root();
    let (mut a, ctx) = app(&root);
    let shipped = group(&a, 1);
    a.execute(&format!("operandi.workbench.edit form:{SHIPPED}"));
    step(&mut a, &ctx);
    a.execute("operandi.workbench.add Grow");
    assert_ne!(group(&a, 1), shipped);
    a.execute("operandi.workbench.undo");
    assert_eq!(group(&a, 1), shipped, "{}", a.status);
}

/// Pick to Add with the Dynamic Toolbox: a tool set's button opens the
/// set, and a click on a tool in it adds that tool without starting it.
#[test]
fn picking_opens_tool_sets_and_adds_tools() {
    let root = data_root();
    let (mut a, ctx) = app(&root);
    a.execute(&format!("operandi.workbench.edit form:{SHIPPED}"));
    a.execute("operandi.workbench.pick on:true");
    step(&mut a, &ctx);
    let before = commands(&a.own_group(&format!("{SHIPPED}#1")).unwrap());
    a.workbench.click_now = true;
    a.execute("operandi.toolbox.set Brush");
    assert_eq!(a.layouts.tool_set, ToolSet::Brush, "opened, not added");
    a.workbench.click_now = true;
    a.execute("operandi.toolbox.set Model");
    a.category = Category::Polygon;
    step(&mut a, &ctx);
    assert!(!a.forms.is_changed(SHIPPED), "nothing was added");
    let bevel = crate::toolbox_form_tests::button_by_line(&a, "Smooth Shift").center();
    click(&mut a, &ctx, bevel);
    assert!(a.editor.session.live.is_none(), "picked, not started");
    let after = commands(&group(&a, 1));
    assert_eq!(after.len(), before.len() + 1, "{}", a.status);
    assert_eq!(after.last().map(String::as_str), Some("Smooth Shift"));
    assert!(popped(&a, SHIPPED), "it stays open");
}

/// Right-clicks `at` and picks Add This Button from its menu.
fn add_this(a: &mut Operandi, ctx: &Context, at: Pos2) {
    draw(a, ctx, SIZE, vec![Event::PointerMoved(at)]);
    for pressed in [true, false] {
        let button = Event::PointerButton {
            pos: at,
            button: egui::PointerButton::Secondary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        draw(a, ctx, SIZE, vec![button]);
    }
    draw(a, ctx, SIZE, vec![]);
    let out = draw(a, ctx, SIZE, vec![]);
    let entry = crate::workbench_tests::text_rect(&out, ADD_THIS).expect("the menu shows");
    click(a, ctx, entry.center());
}

/// While picking, the right-click menu of a button that opens tools adds
/// the button itself and opens nothing: a toolbox button and a tool set.
#[test]
fn right_click_adds_a_button_that_opens_tools() {
    let root = data_root();
    let (mut a, ctx) = app(&root);
    a.category = Category::Deform;
    a.execute(&format!("operandi.workbench.edit form:{SHIPPED}"));
    a.execute("operandi.workbench.pick on:true");
    step(&mut a, &ctx);
    let before = commands(&a.own_group(&format!("{SHIPPED}#1")).unwrap());
    let line = "operandi.toolbox.tab sculpt";
    let tab = crate::toolbox_form_tests::button_by_line(&a, line).center();
    add_this(&mut a, &ctx, tab);
    assert_eq!(a.category, Category::Deform, "not opened");
    a.layouts.tool_set_rects.clear();
    step(&mut a, &ctx);
    let brush = a
        .layouts
        .tool_set_rects
        .iter()
        .find(|(set, _)| *set == ToolSet::Brush)
        .expect("the tool set buttons show")
        .1;
    add_this(&mut a, &ctx, brush.center());
    assert_eq!(a.layouts.tool_set, ToolSet::Model, "not opened");
    let after = commands(&group(&a, 1));
    assert_eq!(after.len(), before.len() + 2, "{}", a.status);
    assert_eq!(after[before.len()], line);
    assert_eq!(after[before.len() + 1], "operandi.toolbox.set Brush");
    assert!(a.workbench.picking, "picking stays on");
}

/// Closing the toolbox ends its editing and picking.
#[test]
fn closing_it_ends_editing() {
    let root = data_root();
    let (mut a, ctx) = app(&root);
    a.execute(&format!("operandi.workbench.edit form:{SHIPPED}"));
    a.execute("operandi.workbench.pick on:true");
    step(&mut a, &ctx);
    a.execute(OPEN_LINE);
    step(&mut a, &ctx);
    assert!(!popped(&a, SHIPPED));
    assert!(a.workbench.editing.is_none() && !a.workbench.picking);
}

/// Edit Workbench opens the Workbench beside the tool bar, which goes back
/// to the tools it showed; Done puts it back.
#[test]
fn the_workbench_is_edited_beside_the_tools() {
    let root = data_root();
    let (mut a, ctx) = app(&root);
    a.execute("operandi.toolbox.tab polygon");
    step(&mut a, &ctx);
    a.execute("operandi.toolbox.set Workbench");
    step(&mut a, &ctx);
    let edit = a.toolbox_rects["Edit Workbench"].center();
    click(&mut a, &ctx, edit);
    assert_eq!(a.workbench.editing.as_deref(), Some(TOOLBOX_WORKBENCH));
    assert!(popped(&a, TOOLBOX_WORKBENCH));
    assert_eq!(a.layouts.tool_set, ToolSet::Model);
    assert_eq!(a.category, Category::Polygon);
    let panel = a.panel_popovers.active.as_ref().unwrap().rect.unwrap();
    let tool = crate::toolbox_form_tests::button_by_line(&a, "Smooth Shift");
    assert!(!panel.intersects(tool), "{panel:?} covers {tool:?}");
    a.execute("operandi.workbench.pick on:true");
    click(&mut a, &ctx, tool.center());
    let bench = a.forms.get(TOOLBOX_WORKBENCH).unwrap();
    assert_eq!(commands(bench), ["Smooth Shift"], "{}", a.status);
    draw(&mut a, &ctx, SIZE, vec![key(Key::Escape)]);
    assert!(!a.workbench.picking && popped(&a, TOOLBOX_WORKBENCH));
    let done = a.toolbox_rects["Done"].center();
    click(&mut a, &ctx, done);
    assert!(!popped(&a, TOOLBOX_WORKBENCH));
    assert_eq!(a.category, Category::Workbench);
    assert_eq!(a.layouts.tool_set, ToolSet::Workbench);
}

/// A Dynamic Toolbox takes buttons only.
#[test]
fn a_property_row_is_refused() {
    let root = data_root();
    let (mut a, ctx) = app(&root);
    a.execute(&format!("operandi.workbench.edit form:{SHIPPED}"));
    frames(&mut a, &ctx, 1);
    a.execute("operandi.workbench.addProperty Bevel/inset");
    assert!(a.status.contains("buttons only"), "{}", a.status);
    assert!(!a.forms.is_changed(SHIPPED));
}
