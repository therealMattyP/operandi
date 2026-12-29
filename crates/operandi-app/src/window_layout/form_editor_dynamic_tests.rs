//! Dynamic Toolbox (form_editor_dynamic.rs, Jason 2026-12-22): + New makes
//! a toolbox whose tools follow the selection mode, and it opens just
//! right of the pointer.
use crate::form::command_form::{self as cf, FormRef, Item, Style};
use crate::form_editor::NewKind;
use crate::layouts_tests::{data_root, frames, launch};
use crate::panel_popover::PopPanel;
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

/// The section headers the toolbox would draw now.
fn sections(a: &Operandi, id: &str) -> Vec<String> {
    cf::plan(&a.forms, id, a.form_level(), &|l| a.line_enabled(l))
        .into_iter()
        .filter_map(|item| match item {
            Item::Section { label, .. } => Some(label),
            _ => None,
        })
        .collect()
}

/// New > Dynamic Toolbox (the + New pop-up) makes a toolbox form with
/// one group per mode, each shown only in its mode, in the Toolbox group,
/// and opens it.
#[test]
fn new_dynamic_toolbox_has_a_group_per_mode() {
    let root = data_root();
    let (mut a, _ctx) = app(&root);
    a.form_editor_make(NewKind::Dynamic, "By Mode");
    let made = a.forms.get("toolbox.by-mode").cloned().expect("made");
    assert_eq!(made.style, Style::Vertical);
    assert_eq!(a.form_group("toolbox.by-mode"), "Toolbox");
    let groups: Vec<(String, Option<String>, usize)> = made
        .controls
        .iter()
        .map(|c| match &c.form {
            Some(FormRef::Inline(g)) => (g.label.clone(), g.show_when.clone(), g.controls.len()),
            other => panic!("not a group: {other:?}"),
        })
        .collect();
    let when = |m: &str| Some(format!("operandi.mode.is {m}"));
    assert_eq!(
        groups,
        vec![
            ("Vertices".to_owned(), when("vertex"), 1),
            ("Edges".to_owned(), when("edge"), 1),
            ("Polygons".to_owned(), when("polygon"), 1),
            ("Items".to_owned(), when("item"), 1),
            ("Materials".to_owned(), when("material"), 1),
        ]
    );
    assert_eq!(
        a.form_editor.selected,
        Some(("toolbox.by-mode".to_owned(), None))
    );
}

/// Its tools follow the selection mode: Edge mode shows the Edge tab's
/// tools only, Polygon mode the Polygon tab's, Item mode the item tools.
#[test]
fn dynamic_toolbox_follows_the_selection_mode() {
    let root = data_root();
    let (mut a, ctx) = app(&root);
    a.form_editor_make(NewKind::Dynamic, "Modes");
    let id = "toolbox.modes";
    let edge = a.forms.get("toolbox.edge").unwrap().controls[0]
        .divider
        .clone()
        .unwrap();
    let poly = a.forms.get("toolbox.polygon").unwrap().controls[0]
        .divider
        .clone()
        .unwrap();
    a.run(Command::Mode(Mode::Edge));
    frames(&mut a, &ctx, 1);
    let shown = sections(&a, id);
    assert!(shown.contains(&edge), "{shown:?}");
    assert!(!shown.contains(&poly), "{shown:?}");
    a.run(Command::Mode(Mode::Polygon));
    frames(&mut a, &ctx, 1);
    let shown = sections(&a, id);
    assert!(shown.contains(&poly) && !shown.contains(&edge), "{shown:?}");
    a.run(Command::Mode(Mode::Item));
    frames(&mut a, &ctx, 1);
    let items = [
        "Add Item",
        "Primitives",
        "Duplicate",
        "Center and Pivot",
        "Match and Parent",
        "Clean Up",
    ];
    assert_eq!(sections(&a, id), items);
}

/// An unknown preset is refused and makes nothing.
#[test]
fn an_unknown_preset_is_refused() {
    let root = data_root();
    let (mut a, _ctx) = app(&root);
    a.execute("operandi.form.new id:toolbox.odd preset:strange");
    assert!(a.forms.get("toolbox.odd").is_none());
    assert!(a.status.contains("isn't one"), "{}", a.status);
}

/// `operandi.panel.popover panel:form.<id>` opens the form just right of
/// the pointer; again closes it; a form that isn't there only reports.
#[test]
fn a_form_opens_just_right_of_the_pointer() {
    let root = data_root();
    let (mut a, ctx) = app(&root);
    a.form_editor_make(NewKind::Dynamic, "Near");
    let size = crate::layouts_tests::SIZE;
    let at = pos2(500., 400.);
    crate::tests::draw(&mut a, &ctx, size, vec![Event::PointerMoved(at)]);
    a.execute("operandi.panel.popover panel:form.toolbox.near");
    assert_eq!(
        a.panel_popovers.active.as_ref().map(|p| p.panel.clone()),
        Some(PopPanel::Form("toolbox.near".into()))
    );
    frames(&mut a, &ctx, 1);
    let rect = a
        .panel_popovers
        .active
        .as_ref()
        .and_then(|p| p.rect)
        .expect("drawn");
    assert!(rect.left() > at.x, "right of the pointer: {rect:?}");
    assert!(rect.top() <= at.y && rect.bottom() > at.y, "{rect:?}");
    a.execute("operandi.panel.popover panel:form.toolbox.near");
    assert!(a.panel_popovers.active.is_none(), "again closes it");
    a.execute("operandi.panel.popover panel:form.toolbox.nowhere");
    assert!(a.panel_popovers.active.is_none());
    assert!(a.status.contains("no form toolbox.nowhere"), "{}", a.status);
}

/// The shipped Dynamic Toolbox is the same as a new one, and no key of
/// its own opens it until the user gives it one (Jason, 2026-12-27: Ctrl+`
/// went when holding Space came).
#[test]
fn the_shipped_dynamic_toolbox_opens_only_on_a_key_the_user_gives_it() {
    use crate::form_editor::dynamic;
    let root = data_root();
    let (mut a, ctx) = app(&root);
    let shipped = a.forms.get(dynamic::SHIPPED).cloned().expect("shipped");
    assert_eq!(shipped.controls, dynamic::controls());
    assert_eq!(a.bindings[dynamic::OPEN_LINE], "");
    let size = crate::layouts_tests::SIZE;
    let at = pos2(500., 400.);
    crate::tests::draw(&mut a, &ctx, size, vec![Event::PointerMoved(at)]);
    let ctrl = Modifiers {
        ctrl: true,
        ..Modifiers::NONE
    };
    let key = |pressed: bool| Event::Key {
        key: Key::Backtick,
        physical_key: None,
        pressed,
        repeat: false,
        modifiers: ctrl,
    };
    crate::tests::draw(&mut a, &ctx, size, vec![key(true), key(false)]);
    assert!(a.panel_popovers.active.is_none(), "no factory key");
    assert!(a.pie.is_none(), "not the Layouts pie either");
    a.bindings
        .insert(dynamic::OPEN_LINE.into(), "Ctrl+`".into());
    crate::tests::draw(&mut a, &ctx, size, vec![key(true)]);
    assert_eq!(
        a.panel_popovers.active.as_ref().map(|p| p.panel.clone()),
        Some(PopPanel::Form(dynamic::SHIPPED.into()))
    );
    assert!(a.pie.is_none(), "not the Layouts pie");
}

/// Dynamic Toolbox is a form property (Jason, 2026-12-24): on, each mode
/// starts with every tool the form had and then changes alone; off, modes
/// that still match are one list again.
#[test]
fn a_form_turns_into_a_dynamic_toolbox_and_back() {
    let root = data_root();
    let (mut a, _ctx) = app(&root);
    let id = "toolbox.mine";
    a.execute(&format!("operandi.form.new id:{id} label:Mine"));
    for line in ["Bevel", "Grow"] {
        a.execute(&format!("operandi.form.add line:{line} form:{id}"));
    }
    let before = a.forms.get(id).cloned().unwrap();
    assert_eq!(before.controls.len(), 2);
    assert!(!a.is_mode_toolbox(id));
    let set = |a: &mut Operandi, on: bool| {
        a.execute(&format!(
            "operandi.form.set attr:dynamic value:{on} form:{id}"
        ));
    };
    set(&mut a, true);
    assert!(a.is_mode_toolbox(id), "{}", a.status);
    let groups = |a: &Operandi| -> Vec<usize> {
        let made = a.forms.get(id).unwrap();
        made.controls
            .iter()
            .map(|c| match &c.form {
                Some(FormRef::Inline(g)) => g.controls.len(),
                other => panic!("not a group: {other:?}"),
            })
            .collect()
    };
    assert_eq!(groups(&a), [2, 2, 2, 2, 2]);
    set(&mut a, false);
    assert_eq!(a.forms.get(id), Some(&before), "back as it was");
    // One mode changed on its own keeps its own group.
    set(&mut a, true);
    a.execute(&format!("operandi.workbench.delete index:0 form:{id}#1"));
    assert_eq!(groups(&a), [2, 1, 2, 2, 2], "{}", a.status);
    set(&mut a, false);
    assert!(!a.is_mode_toolbox(id));
    assert_eq!(groups(&a), [2, 1]);
}

/// A workbench turns into one too, unless it holds Tool Properties rows,
/// which only a workbench draws: then nothing changes.
#[test]
fn a_workbench_turns_into_a_dynamic_toolbox() {
    let root = data_root();
    let (mut a, _ctx) = app(&root);
    let id = "toolbox.bench";
    let dynamic = format!("operandi.form.set attr:dynamic value:true form:{id}");
    a.execute(&format!("operandi.form.new id:{id}"));
    a.execute(&format!(
        "operandi.form.set attr:workbench value:true form:{id}"
    ));
    a.execute(&format!("operandi.workbench.add Bevel form:{id}"));
    a.execute(&format!(
        "operandi.workbench.addProperty Bevel/inset form:{id}"
    ));
    let before = a.forms.get(id).cloned().unwrap();
    a.execute(&dynamic);
    assert!(a.status.contains("buttons only"), "{}", a.status);
    assert_eq!(a.forms.get(id), Some(&before));
    a.execute(&format!("operandi.workbench.delete index:1 form:{id}"));
    a.execute(&dynamic);
    assert!(a.is_mode_toolbox(id), "{}", a.status);
}
