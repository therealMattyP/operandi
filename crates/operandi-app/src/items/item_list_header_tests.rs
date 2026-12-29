//! Items list header in the real UI (spec item-list-header): the Add Item
//! menu, disabled entries, Recent, the toggles, the view-only filter and
//! its layout round trip. Core behaviour is in
//! operandi-core/tests/item_list_header.rs.
use crate::tests::{draw, pointer};
use crate::*;
use operandi_core::camera_light::LightKind;
use operandi_core::item_list::AddItemKind;

const SIZE: Vec2 = vec2(1440., 900.);

fn setup() -> (Operandi, Context) {
    let mut a = Operandi::empty();
    a.run(Command::NewMesh);
    let ctx = Context::default();
    theme::install(&ctx);
    for _ in 0..2 {
        draw(&mut a, &ctx, SIZE, vec![]);
    }
    (a, ctx)
}
fn click(a: &mut Operandi, ctx: &Context, p: Pos2) {
    draw(a, ctx, SIZE, vec![Event::PointerMoved(p)]);
    draw(
        a,
        ctx,
        SIZE,
        vec![
            pointer(p, true, Modifiers::NONE),
            pointer(p, false, Modifiers::NONE),
        ],
    );
    draw(a, ctx, SIZE, vec![]);
}
fn hover(a: &mut Operandi, ctx: &Context, p: Pos2) {
    for _ in 0..3 {
        draw(a, ctx, SIZE, vec![Event::PointerMoved(p)]);
    }
}
fn rect(a: &Operandi, key: &str) -> Rect {
    *a.toolbox_rects
        .get(key)
        .unwrap_or_else(|| panic!("no {key} on screen"))
}
fn open_add_item(a: &mut Operandi, ctx: &Context) {
    a.toolbox_rects.retain(|k, _| !k.starts_with("Add Item"));
    let at = rect(a, "Item list Add Item arrow").center();
    click(a, ctx, at);
}

#[test]
fn header_has_add_item_select_filter_and_no_item_menu() {
    let (a, _) = setup();
    for key in [
        "Scenes Add Item",
        "Item list Add Item arrow",
        "Item list Select",
        "Item list Filter",
        "Item list Only Selected",
        "Item list Notes",
        "Item list Text",
    ] {
        rect(&a, key);
    }
    let labels: Vec<_> = a.toolbox_rects.keys().collect();
    assert!(
        !labels.iter().any(|k| k.contains("Delete Item")),
        "the old Item menu is gone"
    );
}

#[test]
fn add_item_mesh_goes_after_the_selection_and_into_recent() {
    let (mut a, ctx) = setup();
    a.run(Command::NewMesh);
    let first = a.editor.scene.items[0].id;
    a.run(Command::SelectItem(Some(first)));
    open_add_item(&mut a, &ctx);
    let mesh = rect(&a, "Add Item: Mesh").center();
    click(&mut a, &ctx, mesh);
    let names: Vec<_> = a
        .editor
        .scene
        .items
        .iter()
        .map(|i| i.name.as_str())
        .collect();
    assert_eq!(names, ["Mesh", "Mesh (3)", "Mesh (2)"]);
    assert_eq!(a.editor.scene.active().unwrap().name, "Mesh (3)");
    assert_eq!(a.item_list.prefs.recent_kinds(), [AddItemKind::Mesh]);
    // Saved for the next launch.
    let saved = item_list_ui::ItemListPreferences::load(&a.environment.paths().item_list());
    assert_eq!(saved.recent_kinds(), [AddItemKind::Mesh]);
}

#[test]
fn the_arrow_opens_the_same_menu() {
    let (mut a, ctx) = setup();
    a.toolbox_rects.retain(|k, _| !k.starts_with("Add Item"));
    let at = rect(&a, "Item list Add Item arrow").center();
    click(&mut a, &ctx, at);
    rect(&a, "Add Item: Camera");
    rect(&a, "Add Item menu: Lights");
}

/// Only types Operandi makes are listed (Jason, 2026-11-23, IL-Q4): no
/// greyed entries, no categories without one.
#[test]
fn only_types_operandi_makes_are_listed() {
    let (mut a, ctx) = setup();
    open_add_item(&mut a, &ctx);
    rect(&a, "Add Item menu: Lights");
    rect(&a, "Add Item menu: Locators");
    // Deformers has Muscle (MU-16).
    rect(&a, "Add Item menu: Deformers");
    // Particles has the Instancer (issue #134).
    rect(&a, "Add Item menu: Particles");
    for gone in ["Forces", "Other"] {
        assert!(
            !a.toolbox_rects
                .contains_key(&format!("Add Item menu: {gone}")),
            "{gone}"
        );
    }
    let locators = rect(&a, "Add Item menu: Locators").center();
    hover(&mut a, &ctx, locators);
    rect(&a, "Add Item: Group Locator");
    assert!(!a.toolbox_rects.contains_key("Add Item: Texture Locator"));
    let particles = rect(&a, "Add Item menu: Particles").center();
    hover(&mut a, &ctx, particles);
    rect(&a, "Add Item: Instancer");
}

#[test]
fn recent_shows_none_when_empty_and_lists_newest_first() {
    let (mut a, ctx) = setup();
    open_add_item(&mut a, &ctx);
    let recent = rect(&a, "Add Item menu: Recent").center();
    hover(&mut a, &ctx, recent);
    rect(&a, "Add Item: (none)");
    a.add_item(AddItemKind::Light(LightKind::Spot));
    a.add_item(AddItemKind::Camera);
    assert_eq!(
        a.item_list.prefs.recent_kinds(),
        [AddItemKind::Camera, AddItemKind::Light(LightKind::Spot)]
    );
}

#[test]
fn command_line_adds_items_and_runs_patterns() {
    let (mut a, _) = setup();
    a.execute("item.add light.spot");
    assert_eq!(a.editor.scene.active().unwrap().name, "Spot Light");
    a.execute("item.pattern hide *light");
    assert!(!a.editor.scene.active().unwrap().visible);
    a.execute("item.add nosuchtype");
    assert!(a.status.contains("item.create <type>"), "{}", a.status);
    // A script's spelling, type:<type>, adds the item too.
    a.execute("item.create type:camera");
    assert_eq!(a.editor.scene.active().unwrap().name, "Camera");
    // LS-01: "locator" is the plain Locator's type name.
    a.execute("item.add locator");
    assert!(a.editor.scene.active().unwrap().is_plain_locator());
    assert_eq!(a.editor.scene.active().unwrap().name, "Locator");
}

/// NI-02: L and `item.create` make their item at the top level, also with
/// a child selected; it used to join the child's parent and follow it.
#[test]
fn a_created_item_never_joins_the_selected_items_parent() {
    let (mut a, _) = setup();
    a.execute("item.create locator");
    let parent = a.editor.scene.selection.item.unwrap();
    a.execute(&format!("item.create locator parent:{parent}"));
    let child = a.editor.scene.selection.item.unwrap();
    assert_eq!(a.editor.scene.item(child).unwrap().parent, Some(parent));
    for line in ["Add Locator", "item.create locator", "item.create camera"] {
        a.run(Command::SelectItem(Some(child)));
        a.execute(line);
        let new = a.editor.scene.active().unwrap();
        assert_ne!(new.id, child, "{line}: {}", a.status);
        assert_eq!(new.parent, None, "{line}");
    }
}

#[test]
fn filters_change_only_the_view_and_save_with_the_layout() {
    let (mut a, ctx) = setup();
    a.run(Command::AddItem(AddItemKind::Camera));
    let before = a.editor.scene.clone();
    let mesh = a.editor.scene.items[0].id;
    a.item_list
        .filter
        .types
        .set(operandi_core::item_list::ItemType::Camera, false);
    a.item_list.filter.flatten = true;
    a.scene_rows.clear();
    for _ in 0..2 {
        draw(&mut a, &ctx, SIZE, vec![]);
    }
    assert_eq!(a.scene_rows.keys().copied().collect::<Vec<_>>(), [mesh]);
    assert_eq!(a.editor.scene, before);

    let json = a.layout_json(&ctx);
    let mut b = Operandi::empty();
    let path = std::env::temp_dir().join(format!("operandi-il-layout-{}.json", std::process::id()));
    std::fs::write(&path, json).unwrap();
    b.load_layout_from(&ctx, &path);
    assert_eq!(b.item_list.filter, a.item_list.filter);
    std::fs::remove_file(path).ok();
}

#[test]
fn text_toggle_shows_the_search_row_and_off_clears_it() {
    let (mut a, ctx) = setup();
    let text = rect(&a, "Item list Text").center();
    click(&mut a, &ctx, text);
    assert_eq!(a.item_list.filter.text.as_deref(), Some(""));
    a.item_list.filter.text = Some("zzz".into());
    a.scene_rows.clear();
    draw(&mut a, &ctx, SIZE, vec![]);
    assert!(a.scene_rows.is_empty(), "nothing matches");
    click(&mut a, &ctx, text);
    assert_eq!(a.item_list.filter.text, None);
}

/// #280: with the Add Item browser pinned open beside the work, a tool key
/// pressed over the viewport starts its tool, and Esc there leaves the
/// browser open. Over the browser it keeps the keys (its Esc closes it).
/// Unpinned, it keeps them wherever the pointer is (UIC-181).
#[test]
fn a_pinned_add_item_browser_leaves_tool_keys_to_the_viewport() {
    use crate::item_list_ui::ADD_ITEM;
    let mut a = crate::tests::box_app();
    let ctx = Context::default();
    theme::install(&ctx);
    a.add_browsers
        .entry(ADD_ITEM)
        .or_insert_with(|| {
            (
                Default::default(),
                Rect::from_min_size(pos2(1200., 120.), vec2(90., 20.)),
            )
        })
        .0
        .open = true;
    let state = |a: &Operandi| a.add_browsers[ADD_ITEM].0.clone();
    for _ in 0..2 {
        draw(&mut a, &ctx, SIZE, vec![]);
    }
    let window = crate::add_browser::RECTS.with(|r| {
        r.borrow()
            .iter()
            .rev()
            .find(|(t, _)| t == "window")
            .map(|(_, r)| *r)
            .unwrap()
    });
    let view = pos2(a.viewport_rect.left() + 60., a.viewport_rect.center().y);
    assert!(!window.contains(view), "{window:?} covers {view:?}");
    // Unpinned, it owns the keys wherever the pointer is.
    hover(&mut a, &ctx, view);
    assert!(state(&a).owns_keys && a.menu_owned_input);
    a.add_browsers.get_mut(ADD_ITEM).unwrap().0.pinned = true;
    hover(&mut a, &ctx, view);
    assert!(!state(&a).owns_keys && !a.menu_owned_input);
    assert_eq!(a.bindings.get("Move").map(String::as_str), Some("W"));
    // The issue's steps: click in the viewport (the search field, which
    // took the keyboard when the browser opened, lets go), then press W.
    click(&mut a, &ctx, view);
    assert!(state(&a).open, "a click outside closed the pinned browser");
    draw(&mut a, &ctx, SIZE, vec![crate::tests::key(Key::W)]);
    assert_eq!(
        a.editor.session.live.as_ref().map(|l| l.tool),
        Some(operandi_core::Tool::Move),
        "{}",
        a.status
    );
    assert!(state(&a).open);
    // Over the browser it takes the keys back: Esc closes it.
    hover(&mut a, &ctx, window.center());
    assert!(state(&a).owns_keys);
    draw(&mut a, &ctx, SIZE, vec![crate::tests::key(Key::Escape)]);
    assert!(!state(&a).open, "Esc over the browser left it open");
    // Closed, it's unpinned: it opens again beside its button.
    assert!(!state(&a).pinned && state(&a).place.is_none());
    a.add_browsers.get_mut(ADD_ITEM).unwrap().0.open = true;
    draw(&mut a, &ctx, SIZE, vec![]);
    assert!(state(&a).open && !state(&a).pinned);
}

/// #280: Esc over the viewport is the viewport's (it drops the tool), not
/// the pinned browser's.
#[test]
fn esc_over_the_viewport_leaves_a_pinned_browser_open() {
    use crate::item_list_ui::ADD_ITEM;
    let (mut a, ctx) = setup();
    let mut browser = crate::add_browser::State::default();
    browser.open = true;
    browser.pinned = true;
    a.add_browsers.insert(
        ADD_ITEM,
        (
            browser,
            Rect::from_min_size(pos2(1200., 120.), vec2(90., 20.)),
        ),
    );
    let view = pos2(a.viewport_rect.left() + 60., a.viewport_rect.center().y);
    hover(&mut a, &ctx, view);
    draw(&mut a, &ctx, SIZE, vec![crate::tests::key(Key::Escape)]);
    assert!(a.add_browsers[ADD_ITEM].0.open);
}
