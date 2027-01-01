//! The Main tab (version 3 of the 2026-12-31 mockups; Jason,
//! 2026-12-31): nested shapes and curves on top, the selection mode's own
//! tools and commands below.
use crate::form::command_form::{Control, Form, FormRef, FormStore, Style};
use crate::toolbox_form::{self, CREATE_FORM, EDGE_FORM, POLYGON_FORM, VERTEX_FORM};
use crate::toolbox_form_tests::button_by_line;
use crate::*;

const SIZE: Vec2 = vec2(1440., 2000.);

fn create(mode: Mode) -> (Operandi, Context) {
    let ctx = Context::default();
    theme::install(&ctx);
    let mut a = Operandi::empty();
    a.run(Command::NewMesh);
    a.category = toolbox::Category::Create;
    a.run(Command::Mode(mode));
    for _ in 0..2 {
        crate::tests::draw(&mut a, &ctx, SIZE, vec![]);
    }
    (a, ctx)
}

fn form(id: &str) -> Form {
    toolbox_form::shipped_store(None).get(id).unwrap().clone()
}

/// The controls of the Main tab's section whose id is `id`.
fn section(id: &str) -> Vec<Control> {
    let create = form(CREATE_FORM);
    let start = create
        .controls
        .iter()
        .position(|c| c.id.as_deref() == Some(id))
        .unwrap_or_else(|| panic!("no section {id}"));
    let rest = create.controls[start + 1..].iter();
    rest.take_while(|c| c.divider.is_none()).cloned().collect()
}

/// Every command button in `controls`, those in rows and lists included.
fn buttons(controls: &[Control]) -> Vec<Control> {
    let mut out = Vec::new();
    for c in controls {
        match &c.form {
            Some(FormRef::Inline(inner)) => out.extend(buttons(&inner.controls)),
            _ if c.command.is_some() => out.push(c.clone()),
            _ => {}
        }
    }
    out
}

/// The buttons in the menu named `label` in `controls`' rows.
fn menu(controls: &[Control], label: &str) -> Vec<Control> {
    controls
        .iter()
        .find_map(|c| match &c.form {
            Some(FormRef::Inline(inner)) if inner.style == Style::Menu && c.label == label => {
                Some(inner.controls.clone())
            }
            Some(FormRef::Inline(inner)) => {
                Some(menu(&inner.controls, label)).filter(|m| !m.is_empty())
            }
            _ => None,
        })
        .unwrap_or_default()
}

/// The mode tools and commands are the same buttons as on the mode's own
/// tab (Pen is at the top already), so a change there must come here too.
#[test]
fn each_mode_s_tools_and_commands_match_its_own_tab() {
    for (tab, word, title) in [
        (VERTEX_FORM, "vertex", "Vertex"),
        (EDGE_FORM, "edge", "Edge"),
        (POLYGON_FORM, "polygon", "Polygon"),
    ] {
        let own = form(tab).controls;
        let split = own.iter().position(|c| c.heading.is_some()).unwrap();
        let here = section(&format!("create-{word}-tools"));
        let commands = menu(&here, "Commands");
        assert_eq!(commands, own[split + 1..], "{title} Commands");
        let pen = |c: &Control| c.command.as_deref() == Some("Polygon Pen");
        let mut want = buttons(&own[..split]);
        want.retain(|c| !pen(c));
        let mut tools = buttons(&here);
        tools.retain(|c| !commands.contains(c));
        assert_eq!(tools.remove(0).label, "DForm", "{title}: DForm leads");
        let key = |c: &Control| c.command.clone();
        want.sort_by_key(key);
        tools.sort_by_key(key);
        assert_eq!(tools, want, "{title} Tools");
    }
}

/// Items mode's groups hold what the Items toolbox does.
#[test]
fn the_item_groups_match_the_items_toolbox() {
    let items = form("toolbox.items").controls;
    let here = section("create-item-tools");
    for group in [
        "Duplicate",
        "Center and Pivot",
        "Match and Parent",
        "Clean Up",
    ] {
        let start = items
            .iter()
            .position(|c| c.divider.as_deref() == Some(group))
            .unwrap();
        let own: Vec<Control> = items[start + 1..]
            .iter()
            .take_while(|c| c.divider.is_none())
            .cloned()
            .collect();
        assert_eq!(menu(&here, group), buttons(&own), "{group}");
    }
}

/// The top never moves; the lower part shows the current mode's tools.
#[test]
fn the_lower_part_follows_the_selection_mode() {
    let (a, _) = create(Mode::Item);
    let top = ["Cube", "Text", "Polygon Pen", "Cut Selection"].map(|l| button_by_line(&a, l));
    assert!(a.form_rects.contains_key("item.create mesh"));
    assert!(!a.form_rects.contains_key("Center X"), "nothing to center");
    for (mode, tool) in [
        (Mode::Vertex, "Vertex Bevel"),
        (Mode::Edge, "Edge Bevel"),
        (Mode::Polygon, "Bevel"),
    ] {
        let (a, _) = create(mode);
        let now = ["Cube", "Text", "Polygon Pen", "Cut Selection"].map(|l| button_by_line(&a, l));
        assert_eq!(top, now, "{mode:?}: the top stays put");
        for line in ["Center X", "DForm", tool, "menu:Commands"] {
            assert!(a.form_rects.contains_key(line), "{mode:?}: {line}");
        }
        assert!(!a.form_rects.contains_key("item.create mesh"), "{mode:?}");
    }
}

/// UIC-25/27: a button with a list behind it still turns into its held-key
/// alternate, and so does a line in the list.
#[test]
fn sphere_and_ellipsoid_keep_their_held_keys() {
    let shift = Modifiers::SHIFT;
    for (line, name) in [("Sphere", "Sphere"), ("Ellipsoid", "Teapot")] {
        let (mut a, ctx) = create(Mode::Item);
        crate::toolbox_form_tests::click_line(&mut a, &ctx, line, shift);
        let item = a.editor.scene.active().unwrap();
        assert!(item.name.starts_with(name), "{}: {}", item.name, a.status);
        assert!(!item.mesh.faces.is_empty());
        assert!(!a.editor.session.has_active_task(), "no drag");
    }
}

/// A click on a menu's line runs it (Measure, then Ruler).
#[test]
fn measure_opens_a_menu_of_its_tools() {
    let (mut a, ctx) = create(Mode::Polygon);
    crate::toolbox_form_tests::click_line(&mut a, &ctx, "Ruler", Modifiers::NONE);
    assert!(a.line_state("Ruler").unwrap().on, "{}", a.status);
}

/// Every tool row has its key in the bottom-right corner, where Bevel's B
/// is, and beside the triangle of a button with a list (Jason,
/// 2026-12-31).
#[test]
fn keys_sit_in_the_bottom_right_corner() {
    fn key_rect(shape: &Shape, key: &str) -> Option<Rect> {
        match shape {
            Shape::Text(text) if text.galley.text() == key => Some(text.visual_bounding_rect()),
            Shape::Vec(shapes) => shapes.iter().find_map(|s| key_rect(s, key)),
            _ => None,
        }
    }
    let (mut a, ctx) = create(Mode::Polygon);
    for (tab, line, cue) in [
        (toolbox::Category::Create, "Bevel", false),
        (toolbox::Category::Create, "DForm", false),
        (toolbox::Category::Deform, "Soft Drag", true),
    ] {
        a.category = tab;
        crate::tests::draw(&mut a, &ctx, SIZE, vec![]);
        let out = crate::tests::draw(&mut a, &ctx, SIZE, vec![]);
        let button = a.form_rects.get(line).copied();
        let button = button.unwrap_or_else(|| a.toolbox_rects[line]);
        let key = crate::input::display_chord(a.bindings.get(line).unwrap());
        let at = out
            .shapes
            .iter()
            .filter_map(|s| key_rect(&s.shape, &key))
            .find(|r| button.contains_rect(*r))
            .unwrap_or_else(|| panic!("{line}: no {key} on the button"));
        assert!(
            at.center().y > button.center().y + 3.,
            "{line}: {at:?} in {button:?}"
        );
        let right = button.right() - at.right();
        let room = if cue { 8.0..12. } else { 1.0..5. };
        assert!(room.contains(&right), "{line}: {right}");
    }
}

/// TMB-11: the collapsed pop-out lists one tool per row, and words that
/// have an icon in Open's rows (Cut, Copy, Paste, Measure, Snaps) are rows
/// like the tools' own, icon first. Center's letters stay letters.
#[test]
fn the_collapsed_list_gives_cut_and_copy_their_icons() {
    let (mut a, ctx) = create(Mode::Polygon);
    a.set_toolbar_mode(crate::toolbar_mode::ToolbarMode::Collapsed);
    crate::tests::draw(&mut a, &ctx, SIZE, vec![]);
    let tab = a.toolbox_rects["Category Main"].center();
    for _ in 0..3 {
        crate::tests::draw(&mut a, &ctx, SIZE, vec![Event::PointerMoved(tab)]);
    }
    let row = |line: &str| a.form_rects[line];
    let tool = row("Cylinder");
    for line in ["Cut Selection", "Copy Selection", "Paste Selection"] {
        assert_eq!(row(line).size(), tool.size(), "{line}");
        assert_eq!(row(line).left(), tool.left(), "{line}");
    }
    assert!(row("Cut Selection").bottom() <= row("Copy Selection").top());
    assert!(row("Center X").height() < tool.height());
}

/// The tab was named Create until 2026-12-31. Saved layouts, tab orders
/// and scripts with the old name open it, and the user's own copy of its
/// form keeps its buttons and takes the new name.
#[test]
fn the_old_name_create_still_works() {
    use toolbox::Category;
    assert_eq!(Category::Create.label(), "Main");
    for name in ["create", "Create", "main"] {
        assert_eq!(Category::named(name), Some(Category::Create), "{name}");
    }
    let (mut a, _) = create(Mode::Polygon);
    a.category = Category::Edge;
    a.execute_from(operandi_core::Source::Script, "operandi.toolbox.tab create");
    assert_eq!(a.category, Category::Create, "{}", a.status);
    assert_eq!(a.status, "Main tab");

    let folder = crate::layouts_tests::data_root().join("old-create-form");
    std::fs::create_dir_all(&folder).unwrap();
    let mut old = form(CREATE_FORM);
    old.label = "Create".into();
    old.controls.truncate(3);
    std::fs::write(folder.join("toolbox.create.json"), old.to_json()).unwrap();
    let store = FormStore::read(&[], Some(&folder));
    let mine = store.get(CREATE_FORM).unwrap();
    assert_eq!((mine.label.as_str(), mine.controls.len()), ("Main", 3));
}
